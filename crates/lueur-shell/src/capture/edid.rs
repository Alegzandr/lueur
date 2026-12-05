//! The name a monitor gives itself on Linux, read from its EDID.
//!
//! The kernel publishes the EDID of every connector, to any user, in
//! `/sys/class/drm/card<N>-<connector>/edid`. `xcap` names a monitor by its
//! X11 output ("DP-1"), on a Wayland session too, where it lists the outputs
//! of XWayland; that output name is what finds the connector here.
//!
//! Only the reading of the files is Linux code. Finding the connector and
//! reading the name out of the block are plain functions, tested everywhere.

/// The eight bytes every EDID block starts with.
const HEADER: [u8; 8] = [0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00];
/// The length of the base block, which holds the four descriptors.
const BASE_BLOCK: usize = 128;
/// Where the four 18-byte descriptors of the base block start.
const DESCRIPTORS: [usize; 4] = [54, 72, 90, 108];
/// The tag of the descriptor that holds the product name.
const PRODUCT_NAME: u8 = 0xFC;

/// The product name in an EDID ("DELL U2720Q"). None when the block is cut
/// short or is not an EDID, or when the monitor does not say what it is
/// called, which is common for a laptop's own panel.
pub(super) fn product_name(edid: &[u8]) -> Option<String> {
    let block = edid.get(..BASE_BLOCK)?;
    if block[..HEADER.len()] != HEADER {
        return None;
    }
    DESCRIPTORS.iter().find_map(|&at| {
        let descriptor = &block[at..at + 18];
        // A descriptor that starts with anything but three zeros is a video
        // timing, whose fourth byte is not a tag.
        if descriptor[..3] != [0, 0, 0] || descriptor[3] != PRODUCT_NAME {
            return None;
        }
        // The text is up to 13 bytes, ended by a line feed when shorter and
        // then padded with spaces. It is code page 437: only its ASCII part
        // reads the same everywhere, so the rest is dropped.
        let name: String = descriptor[5..]
            .iter()
            .take_while(|&&byte| byte != 0x0A)
            .filter(|&&byte| byte == b' ' || byte.is_ascii_graphic())
            .map(|&byte| char::from(byte))
            .collect();
        let name = name.trim();
        (!name.is_empty()).then(|| name.to_owned())
    })
}

/// The entries of `/sys/class/drm` that stand for `connector`, in order:
/// "DP-1" is "card0-DP-1" and "card1-DP-1", not "card0-DP-10" nor
/// "card0-eDP-1". A computer with two graphics cards may have the same
/// connector on each.
pub(super) fn entries_for<'a>(connector: &str, entries: &'a [String]) -> Vec<&'a str> {
    let kernel = kernel_connector(connector);
    let mut found: Vec<&str> = entries
        .iter()
        .map(String::as_str)
        .filter(|entry| connector_of(entry) == Some(kernel.as_str()))
        .collect();
    found.sort_unstable();
    found
}

/// The connector an entry of `/sys/class/drm` stands for: what follows
/// "card", the card's number and a dash. None for the other entries there
/// ("card0", "renderD128", "version").
fn connector_of(entry: &str) -> Option<&str> {
    let rest = entry.strip_prefix("card")?;
    let (card, connector) = rest.split_once('-')?;
    let numbered = !card.is_empty() && card.bytes().all(|byte| byte.is_ascii_digit());
    (numbered && !connector.is_empty()).then_some(connector)
}

/// The kernel's name for a connector as X11 names it. They are the same
/// but for HDMI: the X server's own driver says "HDMI-1" where the kernel
/// says "HDMI-A-1".
fn kernel_connector(connector: &str) -> String {
    match connector.strip_prefix("HDMI-") {
        Some(number) if !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()) => {
            format!("HDMI-A-{number}")
        }
        _ => connector.to_owned(),
    }
}

/// Whether these connectors are numbered from zero, which the kernel never
/// does: some X11 drivers do, and their "HDMI-A-1" is then the kernel's
/// "HDMI-A-2". Their names would find another monitor's EDID, so none of
/// them is looked up.
pub(super) fn numbered_from_zero(connectors: &[String]) -> bool {
    connectors.iter().any(|connector| {
        connector
            .rsplit_once('-')
            .is_some_and(|(_, number)| number == "0")
    })
}

/// The names of the monitors on these connectors, in the same order, empty
/// for one that gives none or whose connector is not found. Nothing here is
/// an error to report: the picker then calls the monitor by its number.
#[cfg(target_os = "linux")]
pub(super) fn names(connectors: &[String]) -> Vec<String> {
    const DRM: &str = "/sys/class/drm";
    if numbered_from_zero(connectors) {
        return vec![String::new(); connectors.len()];
    }
    let entries: Vec<String> = std::fs::read_dir(DRM)
        .map(|dir| {
            dir.flatten()
                .filter_map(|entry| entry.file_name().into_string().ok())
                .collect()
        })
        .unwrap_or_default();
    connectors
        .iter()
        .map(|connector| {
            entries_for(connector, &entries)
                .into_iter()
                .find_map(|entry| {
                    let edid = std::fs::read(format!("{DRM}/{entry}/edid")).ok()?;
                    product_name(&edid)
                })
                .unwrap_or_default()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A base block with nothing in its four descriptors but video timings.
    fn block() -> Vec<u8> {
        let mut edid = vec![0u8; BASE_BLOCK];
        edid[..HEADER.len()].copy_from_slice(&HEADER);
        for at in DESCRIPTORS {
            // A pixel clock, which is what tells a timing from a descriptor.
            edid[at] = 0x02;
            edid[at + 1] = 0x3A;
        }
        edid
    }

    /// Write a descriptor of this tag in one of the four places, its text
    /// ended by a line feed and padded with spaces as monitors do.
    fn describe(edid: &mut [u8], place: usize, tag: u8, text: &[u8]) {
        let at = DESCRIPTORS[place];
        edid[at..at + 5].copy_from_slice(&[0, 0, 0, tag, 0]);
        let field = &mut edid[at + 5..at + 18];
        field.fill(b' ');
        field[..text.len()].copy_from_slice(text);
        if text.len() < field.len() {
            field[text.len()] = 0x0A;
        }
    }

    fn list(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    #[test]
    fn the_name_is_read_from_whichever_descriptor_holds_it() {
        let mut edid = block();
        describe(&mut edid, 2, PRODUCT_NAME, b"DELL U2720Q");
        assert_eq!(product_name(&edid).as_deref(), Some("DELL U2720Q"));

        let mut edid = block();
        // A serial number comes first on many monitors, with another tag.
        describe(&mut edid, 1, 0xFF, b"H4ZN123456");
        describe(&mut edid, 3, PRODUCT_NAME, b"LG ULTRAGEAR+");
        assert_eq!(product_name(&edid).as_deref(), Some("LG ULTRAGEAR+"));
    }

    #[test]
    fn a_name_of_thirteen_letters_has_no_line_feed() {
        let mut edid = block();
        describe(&mut edid, 0, PRODUCT_NAME, b"ABCDEFGHIJKLM");
        assert_eq!(product_name(&edid).as_deref(), Some("ABCDEFGHIJKLM"));
    }

    #[test]
    fn what_is_not_plain_ascii_is_left_out_of_the_name() {
        let mut edid = block();
        describe(&mut edid, 0, PRODUCT_NAME, b"  VG27\x00\x81A Q ");
        assert_eq!(product_name(&edid).as_deref(), Some("VG27A Q"));
    }

    #[test]
    fn a_monitor_that_does_not_name_itself_has_no_name() {
        assert_eq!(product_name(&block()), None);

        let mut edid = block();
        describe(&mut edid, 1, 0xFF, b"H4ZN123456");
        assert_eq!(product_name(&edid), None);

        let mut edid = block();
        describe(&mut edid, 1, PRODUCT_NAME, b"");
        assert_eq!(product_name(&edid), None);
    }

    #[test]
    fn a_timing_whose_fourth_byte_looks_like_the_tag_is_not_a_name() {
        let mut edid = block();
        edid[DESCRIPTORS[0] + 3] = PRODUCT_NAME;
        assert_eq!(product_name(&edid), None);
    }

    #[test]
    fn a_block_cut_short_or_without_its_header_is_not_read() {
        let mut edid = block();
        describe(&mut edid, 0, PRODUCT_NAME, b"DELL U2720Q");
        assert_eq!(product_name(&edid[..BASE_BLOCK - 1]), None);
        assert_eq!(product_name(&[]), None);

        edid[0] = 0xFF;
        assert_eq!(product_name(&edid), None);
    }

    #[test]
    fn the_blocks_after_the_first_are_ignored() {
        let mut edid = block();
        describe(&mut edid, 0, PRODUCT_NAME, b"DELL U2720Q");
        edid.extend_from_slice(&[0xFF; BASE_BLOCK]);
        assert_eq!(product_name(&edid).as_deref(), Some("DELL U2720Q"));
    }

    #[test]
    fn a_connector_is_found_on_every_card_that_has_it() {
        let entries = list(&[
            "version",
            "card1-DP-1",
            "card0",
            "renderD128",
            "card0-DP-10",
            "card0-eDP-1",
            "card0-DP-1",
            "card0-HDMI-A-1",
            "card10-DP-1",
        ]);
        assert_eq!(
            entries_for("DP-1", &entries),
            ["card0-DP-1", "card1-DP-1", "card10-DP-1"]
        );
        assert_eq!(entries_for("eDP-1", &entries), ["card0-eDP-1"]);
        assert_eq!(entries_for("DP-10", &entries), ["card0-DP-10"]);
        assert!(entries_for("DP-2", &entries).is_empty());
        assert!(entries_for("XWAYLAND0", &entries).is_empty());
        assert!(entries_for("", &entries).is_empty());
    }

    #[test]
    fn an_entry_that_is_not_a_connector_is_never_one() {
        let entries = list(&["card-DP-1", "cardX-DP-1", "DP-1", "card0-", "card0"]);
        assert!(entries_for("DP-1", &entries).is_empty());
        assert!(entries_for("", &entries).is_empty());
    }

    #[test]
    fn hdmi_is_found_under_either_way_of_writing_it() {
        let entries = list(&["card0-HDMI-A-1", "card0-HDMI-A-2", "card0-DP-1"]);
        assert_eq!(entries_for("HDMI-1", &entries), ["card0-HDMI-A-1"]);
        assert_eq!(entries_for("HDMI-A-2", &entries), ["card0-HDMI-A-2"]);
        assert!(entries_for("HDMI-3", &entries).is_empty());
    }

    #[test]
    fn connectors_numbered_from_zero_are_not_the_kernels() {
        assert!(numbered_from_zero(&list(&["HDMI-A-0", "HDMI-A-1"])));
        assert!(numbered_from_zero(&list(&["DP-2", "HDMI-0"])));
        assert!(!numbered_from_zero(&list(&["DP-1", "HDMI-A-1", "eDP-1"])));
        assert!(!numbered_from_zero(&list(&["DP-10", "XWAYLAND0"])));
        assert!(!numbered_from_zero(&[]));
    }
}
