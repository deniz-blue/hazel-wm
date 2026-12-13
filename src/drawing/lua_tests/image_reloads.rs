use std::{
    fs::File,
    path::PathBuf,
    rc::Rc,
    time::{Duration, SystemTime},
};

use smithay::utils::Size;

use crate::drawing::{
    drawable::{Drawable, DrawableParent},
    image::{DecodedImage, ImageRendering},
    listing::ListedDrawable,
    png_image::write_test_png,
    vector_image::OPAQUE_BLACK,
};
use crate::lua::tests::session::Session;

fn session_showing_an_image(name: &str) -> (Session, PathBuf) {
    let mut session = Session::start(name);
    let file = session.write_config_file("dot.png", "");
    write_test_png(&file, 2, 2, png::ColorType::Rgb, &[0; 12]);
    session.write_config_file("main.lua", &format!("wm.drawables:add(DrawableImage({{ path = {file:?} }}))"));
    session.reload();
    (session, file)
}

fn first_on_desktop(session: &Session) -> Rc<ListedDrawable> {
    let drawing = &session.server.hazel.compositor.drawing;
    drawing.lay_out(&DrawableParent::Desktop, Size::default(), 0.0);
    drawing.on_desktop().remove(0)
}

fn shown_image(session: &Session) -> Rc<DecodedImage> {
    let first = first_on_desktop(session);
    let drawable = first.drawable.borrow();
    let Drawable::Image(image) = &*drawable else { panic!("the first drawable is not an image") };
    image.image.clone()
}

fn draw_once(session: &Session) {
    let image = shown_image(session);
    let natural = ImageRendering { width: image.width, height: image.height, current_color: OPAQUE_BLACK };
    first_on_desktop(session).prepared.borrow_mut().image(&image, natural);
}

#[test]
fn an_unchanged_image_is_not_decoded_again_and_keeps_its_render_buffer() {
    let (mut session, _) = session_showing_an_image("image-unchanged");
    let before = shown_image(&session);
    draw_once(&session);
    session.reload();
    assert!(Rc::ptr_eq(&before, &shown_image(&session)));
    assert_eq!(before.idle_render_buffers.borrow().len(), 1);
    draw_once(&session);
    assert!(before.idle_render_buffers.borrow().is_empty());
}

#[test]
fn a_changed_image_is_decoded_again_on_reload() {
    let (mut session, file) = session_showing_an_image("image-changed");
    let before = Rc::downgrade(&shown_image(&session));
    let later = SystemTime::now() + Duration::from_secs(60);
    File::options().write(true).open(file).unwrap().set_modified(later).unwrap();
    session.reload();
    shown_image(&session);
    assert!(before.upgrade().is_none());
}

#[test]
fn an_image_no_drawable_uses_any_more_is_dropped_after_the_reload() {
    let (mut session, _) = session_showing_an_image("image-unused");
    let before = Rc::downgrade(&shown_image(&session));
    draw_once(&session);
    session.write_config_file("main.lua", "");
    session.reload();
    assert!(before.upgrade().is_none());
}

#[test]
fn a_failed_reload_keeps_the_images_on_screen() {
    let (mut session, _) = session_showing_an_image("image-failed");
    let before = shown_image(&session);
    session.write_config_file("main.lua", "error('no')");
    session.reload();
    assert!(Rc::ptr_eq(&before, &shown_image(&session)));
}
