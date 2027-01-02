use std::{os::fd::AsFd, path::PathBuf};

use rustix::fs::{MemfdFlags, ftruncate, memfd_create};
use smithay::{
    backend::{
        allocator::{Format, Fourcc, Modifier, format::FormatSet},
        drm::DrmDeviceFd,
    },
    reexports::drm::control::{Device as _, syncobj},
    wayland::drm_syncobj::supports_syncobj_eventfd,
};
use wayland_client::protocol::{wl_buffer::WlBuffer, wl_compositor::WlCompositor, wl_subcompositor::WlSubcompositor, wl_surface::WlSurface};
use wayland_protocols::wp::{
    linux_dmabuf::zv1::client::{zwp_linux_buffer_params_v1, zwp_linux_dmabuf_v1::ZwpLinuxDmabufV1},
    linux_drm_syncobj::v1::client::{
        wp_linux_drm_syncobj_manager_v1::WpLinuxDrmSyncobjManagerV1, wp_linux_drm_syncobj_surface_v1::WpLinuxDrmSyncobjSurfaceV1,
        wp_linux_drm_syncobj_timeline_v1::WpLinuxDrmSyncobjTimelineV1,
    },
};

use crate::{
    compositor::headless_session::{HeadlessHazel, Recorded, TestConnection},
    surface::{
        dmabuf::create_dmabuf_global,
        explicit_sync::{create_syncobj_global, open_gpu_device},
    },
};

const FIRST_WIDTH: i32 = 100;
const HEIGHT: i32 = 100;

struct Timeline {
    device: DrmDeviceFd,
    syncobj: syncobj::Handle,
    shared: WpLinuxDrmSyncobjTimelineV1,
}

impl Timeline {
    fn shared_with(client: &mut TestConnection, device: &DrmDeviceFd) -> Self {
        let syncobj = device.create_syncobj(false).expect("syncobj");
        let fd = device.syncobj_to_fd(syncobj, false).expect("syncobj fd");
        let manager: WpLinuxDrmSyncobjManagerV1 = client.bind();
        let shared = manager.import_timeline(fd.as_fd(), &client.handle(), Recorded);
        Self { device: device.clone(), syncobj, shared }
    }

    fn reach(&self, point: u64) {
        self.device.syncobj_timeline_signal(&[self.syncobj], &[point]).expect("signal");
    }

    fn latest_reached_point(&self) -> u64 {
        let mut points = [0];
        self.device.syncobj_timeline_query(&[self.syncobj], &mut points, false).expect("query");
        points[0]
    }
}

struct SyncingApp {
    server: HeadlessHazel,
    client: TestConnection,
    surface: WlSurface,
    syncobj_surface: WpLinuxDrmSyncobjSurfaceV1,
    acquire: Timeline,
    release: Timeline,
}

fn gpu_that_reports_sync_points() -> Option<DrmDeviceFd> {
    (128..136).filter_map(|minor| open_gpu_device(&PathBuf::from(format!("/dev/dri/renderD{minor}")))).find(supports_syncobj_eventfd)
}

impl SyncingApp {
    fn mapped() -> Option<Self> {
        let Some(device) = gpu_that_reports_sync_points() else {
            eprintln!("Skipped: no GPU here can report sync points");
            return None;
        };
        let mut server = HeadlessHazel::start();
        server.add_output("A", 800, 600);
        server.execute(|hazel| {
            let formats = FormatSet::from_iter([Format { code: Fourcc::Argb8888, modifier: Modifier::Linear }]);
            create_dmabuf_global(&hazel.display_handle, &mut hazel.compositor.protocols.dmabuf_state, None, &formats);
            hazel.compositor.protocols.drm_syncobj_state = create_syncobj_global(&hazel.display_handle, device.clone());
        });
        let mut client = server.connect();
        let surface = client.map_window(&mut server, (FIRST_WIDTH, HEIGHT));
        let manager: WpLinuxDrmSyncobjManagerV1 = client.bind();
        let syncobj_surface = manager.get_surface(&surface, &client.handle(), Recorded);
        let acquire = Timeline::shared_with(&mut client, &device);
        let release = Timeline::shared_with(&mut client, &device);
        Some(Self { server, client, surface, syncobj_surface, acquire, release })
    }

    fn gpu_buffer(&mut self, width: i32) -> WlBuffer {
        let stride = width * 4;
        let memory = memfd_create("hazel-test-dmabuf", MemfdFlags::CLOEXEC).expect("memfd");
        ftruncate(&memory, u64::try_from(stride * HEIGHT).expect("length")).expect("ftruncate");
        let dmabuf: ZwpLinuxDmabufV1 = self.client.bind();
        let params = dmabuf.create_params(&self.client.handle(), Recorded);
        params.add(memory.as_fd(), 0, 0, stride as u32, 0, 0);
        params.create_immed(width, HEIGHT, Fourcc::Argb8888 as u32, zwp_linux_buffer_params_v1::Flags::empty(), &self.client.handle(), Recorded)
    }

    fn commit_synced(&mut self, surface: &WlSurface, syncobj_surface: &WpLinuxDrmSyncobjSurfaceV1, width: i32, frame: u32) {
        let buffer = self.gpu_buffer(width);
        surface.attach(Some(&buffer), 0, 0);
        syncobj_surface.set_acquire_point(&self.acquire.shared, 0, frame);
        syncobj_surface.set_release_point(&self.release.shared, 0, frame);
        surface.commit();
        self.roundtrip();
    }

    fn draw(&mut self, width: i32, frame: u32) {
        let (surface, syncobj_surface) = (self.surface.clone(), self.syncobj_surface.clone());
        self.commit_synced(&surface, &syncobj_surface, width, frame);
    }

    fn finish_drawing(&mut self, frame: u64) {
        self.acquire.reach(frame);
        self.roundtrip();
    }

    fn roundtrip(&mut self) {
        self.client.roundtrip(&mut self.server).expect("roundtrip");
    }

    fn applied_width(&self) -> i32 {
        self.server.hazel.compositor.windows().next().expect("a window").geometry().size.w
    }

    fn is_waiting(&self) -> bool {
        !self.server.hazel.commit_barriers.acquire_waits.is_empty()
    }
}

#[test]
fn a_commit_is_applied_only_once_the_gpu_reaches_its_acquire_point() {
    let Some(mut app) = SyncingApp::mapped() else { return };
    app.draw(120, 1);
    assert_eq!(app.applied_width(), FIRST_WIDTH);
    app.finish_drawing(1);
    assert_eq!(app.applied_width(), 120);
    assert!(!app.is_waiting());
}

#[test]
fn the_release_point_of_a_buffer_is_reached_once_it_is_replaced() {
    let Some(mut app) = SyncingApp::mapped() else { return };
    app.draw(120, 1);
    app.finish_drawing(1);
    app.draw(130, 2);
    assert_eq!(app.release.latest_reached_point(), 0);
    app.finish_drawing(2);
    assert_eq!(app.release.latest_reached_point(), 1);
}

#[test]
fn a_client_that_leaves_mid_wait_is_no_longer_waited_for() {
    let Some(mut app) = SyncingApp::mapped() else { return };
    app.draw(120, 1);
    assert!(app.is_waiting());
    let SyncingApp { mut server, client, .. } = app;
    server.disconnect(client);
    assert!(server.hazel.commit_barriers.acquire_waits.is_empty());
}

#[test]
fn a_subsurface_destroyed_mid_wait_does_not_hold_back_its_parent() {
    let Some(mut app) = SyncingApp::mapped() else { return };
    let compositor: WlCompositor = app.client.bind();
    let subcompositor: WlSubcompositor = app.client.bind();
    let manager: WpLinuxDrmSyncobjManagerV1 = app.client.bind();
    let child = compositor.create_surface(&app.client.handle(), Recorded);
    let role = subcompositor.get_subsurface(&child, &app.surface, &app.client.handle(), Recorded);
    let child_syncobj_surface = manager.get_surface(&child, &app.client.handle(), Recorded);
    app.commit_synced(&child, &child_syncobj_surface, 20, 1);
    app.client.attach_and_commit(&mut app.server, &app.surface, (150, HEIGHT));
    assert_eq!(app.applied_width(), FIRST_WIDTH);

    role.destroy();
    child.destroy();
    app.roundtrip();
    assert_eq!(app.applied_width(), 150);
    assert!(!app.is_waiting());
}
