use std::{fs, sync::LazyLock};

use piaf::{Cea861Capabilities, DisplayCapabilities, ExtensionLibrary, HdrEotf, ManufactureDate, MonitorString, capabilities_from_edid, parse_edid};
use smithay::{
    output::{Output, PhysicalProperties, Subpixel},
    utils::{Raw, Size},
};

pub const UNSTATED_ON_THE_WIRE: &str = "Unknown";

const CTA_861_EXTENSION_TAG: u8 = 0x02;

static PNP_IDS: LazyLock<String> =
    LazyLock::new(|| fs::read("/usr/share/hwdata/pnp.ids").map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).unwrap_or_default());

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MonitorEdid {
    pub make: Option<String>,
    pub model: Option<String>,
    pub serial_number: Option<String>,
    pub manufacture_year: Option<i32>,
    pub refresh_range: Option<RefreshRange>,
    pub hdr: Option<HdrSupport>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RefreshRange {
    pub lowest_millihertz: i32,
    pub highest_millihertz: i32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HdrSupport {
    pub pq: bool,
    pub hlg: bool,
    pub max_luminance: Option<f32>,
    pub max_frame_average_luminance: Option<f32>,
    pub min_luminance: Option<f32>,
}

impl MonitorEdid {
    pub fn parse(blob: &[u8]) -> Option<Self> {
        Self::parse_naming_makers_from(blob, &PNP_IDS)
    }

    fn parse_naming_makers_from(blob: &[u8], pnp_ids: &str) -> Option<Self> {
        let library = ExtensionLibrary::with_standard_handlers();
        let capabilities = capabilities_from_edid(&parse_edid(blob, &library).ok()?, &library);
        let text = |stated: Option<MonitorString>| stated.map(|stated| stated.as_str().to_owned());
        Some(Self {
            make: capabilities.manufacturer.map(|id| company_name(pnp_ids, id.as_str()).unwrap_or(id.as_str()).to_owned()),
            model: text(capabilities.display_name).or_else(|| capabilities.product_code.map(|code| format!("0x{code:04X}"))),
            serial_number: text(capabilities.serial_number_string).or_else(|| capabilities.serial_number.map(|number| format!("0x{number:08X}"))),
            manufacture_year: match capabilities.manufacture_date {
                Some(ManufactureDate::Manufactured { year, .. }) => Some(year.into()),
                _ => None,
            },
            refresh_range: refresh_range_in(&capabilities),
            hdr: hdr_support_in(&capabilities),
        })
    }

    pub fn physical_properties(&self, size: Size<i32, Raw>, subpixel: Subpixel) -> PhysicalProperties {
        let sent = |stated: &Option<String>| stated.clone().unwrap_or_else(|| UNSTATED_ON_THE_WIRE.to_owned());
        PhysicalProperties { size, subpixel, make: sent(&self.make), model: sent(&self.model), serial_number: sent(&self.serial_number) }
    }

    pub fn remember_on(self, output: &Output) {
        output.user_data().insert_if_missing(|| self);
    }

    pub fn remembered_on(output: &Output) -> Self {
        output.user_data().get::<Self>().cloned().unwrap_or_default()
    }
}

fn company_name<'a>(pnp_ids: &'a str, id: &str) -> Option<&'a str> {
    pnp_ids.lines().filter_map(|line| line.split_once('\t')).find(|(listed, _)| *listed == id).map(|(_, name)| name.trim())
}

fn refresh_range_in(capabilities: &DisplayCapabilities) -> Option<RefreshRange> {
    let (lowest, highest) = (i32::from(capabilities.min_v_rate?), i32::from(capabilities.max_v_rate?));
    (lowest > 0 && highest >= lowest).then_some(RefreshRange { lowest_millihertz: lowest * 1000, highest_millihertz: highest * 1000 })
}

fn hdr_support_in(capabilities: &DisplayCapabilities) -> Option<HdrSupport> {
    let block = capabilities.get_extension_data::<Cea861Capabilities>(CTA_861_EXTENSION_TAG)?.hdr_static_metadata.as_ref()?;
    let (pq, hlg) = (block.eotf.contains(HdrEotf::ST2084), block.eotf.contains(HdrEotf::HLG));
    (pq || hlg).then_some(HdrSupport {
        pq,
        hlg,
        max_luminance: block.max_luminance,
        max_frame_average_luminance: block.max_fall,
        min_luminance: block.min_luminance,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAPTOP_PANEL: &[u8] = include_bytes!("edid_samples/cmn-n160jca.edid");
    const HDR_MONITOR: &[u8] = include_bytes!("edid_samples/samsung-odyssey-g60sd.edid");
    const PNP_IDS_EXCERPT: &str = "CMN\tChimei Innolux Corporation\nSAM\tSamsung Electric Company\n";

    fn parsed(blob: &[u8]) -> MonitorEdid {
        MonitorEdid::parse_naming_makers_from(blob, PNP_IDS_EXCERPT).unwrap()
    }

    fn with_block_checksums(mut blob: Vec<u8>) -> Vec<u8> {
        for block in blob.as_chunks_mut::<128>().0 {
            block[127] = block[..127].iter().fold(0u8, |sum, &byte| sum.wrapping_add(byte)).wrapping_neg();
        }
        blob
    }

    #[test]
    fn a_laptop_panel_states_who_made_it_and_no_serial() {
        let panel = parsed(LAPTOP_PANEL);
        assert_eq!(panel.make.as_deref(), Some("Chimei Innolux Corporation"));
        assert_eq!(panel.model.as_deref(), Some("0x1614"));
        assert_eq!(panel.serial_number, None);
        assert_eq!(panel.manufacture_year, Some(2021));
        assert_eq!(panel.refresh_range, Some(RefreshRange { lowest_millihertz: 40_000, highest_millihertz: 60_000 }));
        assert_eq!(panel.hdr, None);
    }

    #[test]
    fn an_hdr_monitor_states_its_name_serial_and_luminance() {
        let monitor = parsed(HDR_MONITOR);
        assert_eq!(monitor.make.as_deref(), Some("Samsung Electric Company"));
        assert_eq!(monitor.model.as_deref(), Some("Odyssey G60SD"));
        assert_eq!(monitor.serial_number.as_deref(), Some("HNAX300071"));
        assert_eq!(monitor.manufacture_year, Some(2024));
        assert_eq!(monitor.refresh_range, Some(RefreshRange { lowest_millihertz: 60_000, highest_millihertz: 255_000 }));
        let hdr = monitor.hdr.unwrap();
        assert!(hdr.pq && !hdr.hlg);
        assert_eq!(hdr.max_luminance.map(f32::round), Some(400.0));
        assert_eq!(hdr.max_frame_average_luminance.map(f32::round), Some(254.0));
        assert_eq!(hdr.min_luminance, None);
    }

    #[test]
    fn a_maker_missing_from_the_list_is_named_by_its_three_letters() {
        assert_eq!(MonitorEdid::parse_naming_makers_from(LAPTOP_PANEL, "").unwrap().make.as_deref(), Some("CMN"));
    }

    #[test]
    fn a_blob_that_is_not_a_whole_sound_edid_states_nothing() {
        assert_eq!(MonitorEdid::parse(&[]), None);
        assert_eq!(MonitorEdid::parse(&[0x5a; 128]), None);
        assert_eq!(MonitorEdid::parse(&LAPTOP_PANEL[..100]), None);
        assert_eq!(MonitorEdid::parse(&HDR_MONITOR[..128]), None);
        for damaged_byte in [20, HDR_MONITOR.len() - 20] {
            let mut blob = HDR_MONITOR.to_vec();
            blob[damaged_byte] ^= 1;
            assert_eq!(MonitorEdid::parse(&blob), None, "byte {damaged_byte}");
        }
    }

    #[test]
    fn a_luminance_byte_of_zero_states_nothing() {
        let mut blob = HDR_MONITOR.to_vec();
        let max_luminance = blob.windows(3).position(|bytes| bytes == [0xe6, 0x06, 0x05]).unwrap() + 4;
        blob[max_luminance..max_luminance + 3].copy_from_slice(&[0, 0, 0x40]);
        let hdr = parsed(&with_block_checksums(blob)).hdr.unwrap();
        assert_eq!((hdr.max_luminance, hdr.max_frame_average_luminance, hdr.min_luminance), (None, None, None));
    }

    #[test]
    fn a_refresh_range_with_a_zero_or_inverted_end_is_not_stated() {
        let range_limits = LAPTOP_PANEL.windows(4).position(|bytes| bytes == [0, 0, 0, 0xfd]).unwrap();
        for (lowest, highest) in [(0, 60), (40, 0), (0, 0), (61, 60)] {
            let mut blob = LAPTOP_PANEL.to_vec();
            blob[range_limits + 5..range_limits + 7].copy_from_slice(&[lowest, highest]);
            assert_eq!(parsed(&with_block_checksums(blob)).refresh_range, None, "{lowest} to {highest}");
        }
    }

    #[test]
    fn no_single_damaged_byte_behind_a_good_checksum_panics_the_parser() {
        for sample in [LAPTOP_PANEL, HDR_MONITOR] {
            for position in 0..sample.len() {
                for value in [0x00, 0x01, 0x1f, 0x7f, 0x80, 0xff] {
                    let mut blob = sample.to_vec();
                    blob[position] = value;
                    MonitorEdid::parse(&with_block_checksums(blob));
                }
            }
        }
    }

    #[test]
    fn what_a_monitor_leaves_out_is_unknown_to_wayland_clients() {
        let panel = parsed(LAPTOP_PANEL);
        let sent = panel.physical_properties((340, 220).into(), Subpixel::Unknown);
        assert_eq!((sent.model.as_str(), sent.serial_number.as_str()), ("0x1614", UNSTATED_ON_THE_WIRE));
    }
}
