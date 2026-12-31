//! What a display says of itself: the first block of its EDID, by the standard E-EDID A.2 of VESA, and what
//! the blocks by CTA-861 after it say about HDR.

use crate::hdr::Brightness;

/// How every one begins.
const BEGIN: [u8; 8] = [0, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0];
const LENGTH: usize = 128;
/// Where the descriptors are, and how long each is.
const DESCRIPTORS: std::ops::Range<usize> = 54..126;
const DESCRIPTOR: usize = 18;
/// What a descriptor is about, if it has a text.
const NAME: u8 = 0xFC;
const SERIAL: u8 = 0xFF;

/// Who a display is.
#[derive(PartialEq, Eq, Debug)]
pub struct Identity {
    /// Its maker, its model and its serial number.
    pub id: String,
    /// Whether it says the last of these. Others of the same model are the same without that.
    pub has_serial: bool,
    /// What it is called, if it says that.
    pub name: Option<String>,
}

/// Reads what is in `edid`, if it is one.
pub fn read(edid: &[u8]) -> Option<Identity> {
    let block = edid.get(..LENGTH)?;
    let sum = block.iter().fold(0_u8, |sum, byte| sum.wrapping_add(*byte));
    if !block.starts_with(&BEGIN) || sum != 0 {
        return None;
    }
    let maker = u16::from_be_bytes([block[8], block[9]]);
    // Three letters of five bits each, of which A is 1.
    let letter = |shift: u16| char::from(b'@' + ((maker >> shift) & 0b1_1111) as u8);
    let maker: String = [10, 5, 0].map(letter).iter().collect();
    let model = u16::from_le_bytes([block[10], block[11]]);
    let number = u32::from_le_bytes([block[12], block[13], block[14], block[15]]);

    let text = |about: u8| {
        let (descriptors, _) = block[DESCRIPTORS].as_chunks::<DESCRIPTOR>();
        let mut descriptors = descriptors.iter();
        let found = descriptors.find(|it| it[..3] == [0, 0, 0] && it[3] == about)?;
        let text = found[5..].split(|byte| *byte == b'\n').next()?;
        let text: String = text
            .iter()
            .map(|byte| char::from(*byte))
            .filter(|letter| letter.is_ascii_graphic() || *letter == ' ')
            .collect();
        let text = text.trim();
        (!text.is_empty()).then(|| text.to_owned())
    };
    let serial = text(SERIAL).or_else(|| (number != 0).then(|| number.to_string()));
    let mut id = format!("{maker}-{model:04X}");
    let has_serial = serial.is_some();
    if let Some(serial) = serial {
        id = format!("{id}-{serial}");
    }
    Some(Identity {
        id,
        has_serial,
        name: text(NAME),
    })
}

/// How a block by CTA-861 begins.
const CTA: u8 = 2;
/// The kind of a data block that says which one it is in its next byte, and those of them that are about HDR.
const EXTENDED: u8 = 7;
const COLORIMETRY: u8 = 5;
const HDR: u8 = 6;
/// What is in these: RGB with BT.2020, and the curve PQ.
const HAS_BT2020: u8 = 1 << 7;
const HAS_PQ: u8 = 1 << 2;

/// How bright the display gets with HDR10, if its `edid` says that it can show that.
pub fn brightness(edid: &[u8]) -> Option<Brightness> {
    read(edid)?;
    let (blocks, _) = edid.as_chunks::<LENGTH>();
    let more = blocks.iter().skip(1).filter(|block| {
        let sum = block.iter().fold(0_u8, |sum, byte| sum.wrapping_add(*byte));
        block[0] == CTA && sum == 0
    });
    let (mut has_bt2020, mut found) = (false, None);
    for block in more {
        // Data blocks are from the fifth byte on, up to where modes are.
        let end = usize::from(block[2]).min(LENGTH - 1);
        let mut rest = block.get(4..end).unwrap_or_default();
        while let [head, after @ ..] = rest {
            let (kind, length) = (head >> 5, usize::from(head & 0b1_1111));
            let Some((data, others)) = after.split_at_checked(length) else {
                break;
            };
            match (kind, data) {
                (EXTENDED, [COLORIMETRY, colors, ..]) => has_bt2020 |= colors & HAS_BT2020 != 0,
                (EXTENDED, [HDR, curves, _, levels @ ..]) if curves & HAS_PQ != 0 => {
                    found = Some(levels_of(levels));
                }
                _ => {}
            }
            rest = others;
        }
    }
    found.filter(|_| has_bt2020)
}

/// Reads how bright it is: the most, the most for all of a picture, and the least. Any can be left out.
fn levels_of(levels: &[u8]) -> Brightness {
    let level = |at: usize| levels.get(at).copied().filter(|level| *level != 0);
    let most = level(0).map(|level| 50.0 * (f64::from(level) / 32.0).exp2());
    let least = most.zip(level(2));
    let least = least.map(|(most, level)| most * (f64::from(level) / 255.0).powi(2) / 100.0);
    Brightness {
        most: most.map(|most| most.round() as u32),
        least: least.map_or(0, |least| (least * 10_000.0).round() as u32),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One by "DEL", of the model A0B1.
    fn edid(number: u32, texts: &[(u8, &str)]) -> Vec<u8> {
        let mut block = vec![0; LENGTH];
        block[..8].copy_from_slice(&BEGIN);
        block[8..10].copy_from_slice(&0b0_00100_00101_01100_u16.to_be_bytes());
        block[10..12].copy_from_slice(&0xA0B1_u16.to_le_bytes());
        block[12..16].copy_from_slice(&number.to_le_bytes());
        for (at, (about, text)) in texts.iter().enumerate() {
            // The first one is a mode.
            let at = DESCRIPTORS.start + (at + 1) * DESCRIPTOR;
            block[at + 3] = *about;
            let text = format!("{text}\n{:12}", "");
            block[at + 5..at + DESCRIPTOR].copy_from_slice(&text.as_bytes()[..13]);
        }
        let sum = block.iter().fold(0_u8, |sum, byte| sum.wrapping_add(*byte));
        block[LENGTH - 1] = sum.wrapping_neg();
        block
    }

    #[test]
    fn a_display_says_who_it_is() {
        let full = edid(7, &[(NAME, "DELL U2720Q"), (SERIAL, "8XK3J")]);
        let identity = Identity {
            id: "DEL-A0B1-8XK3J".into(),
            has_serial: true,
            name: Some("DELL U2720Q".into()),
        };
        assert_eq!(read(&full), Some(identity));
        // A block about more comes after it.
        assert_eq!(read(&[full.clone(), vec![0; 128]].concat()), read(&full));
    }

    #[test]
    fn what_it_does_not_say_is_left_out() {
        let id = |edid: &[u8]| read(edid).map(|it| (it.id, it.has_serial, it.name));
        let known = Some(("DEL-A0B1-7".into(), true, None));
        assert_eq!(id(&edid(7, &[])), known);
        assert_eq!(
            id(&edid(0, &[(NAME, "  ")])),
            Some(("DEL-A0B1".into(), false, None))
        );
    }

    #[test]
    fn what_is_broken_is_none() {
        assert_eq!(read(&[]), None);
        assert_eq!(read(&[0; 128]), None);
        let mut broken = edid(7, &[]);
        broken[12] = 8;
        assert_eq!(read(&broken), None);
        assert_eq!(read(&broken[..100]), None);
    }

    /// A block by CTA-861 with this in it.
    fn more(data: &[&[u8]]) -> Vec<u8> {
        let data = data.concat();
        let mut block = vec![0; LENGTH];
        block[..4].copy_from_slice(&[CTA, 3, 4 + data.len() as u8, 0]);
        block[4..4 + data.len()].copy_from_slice(&data);
        let sum = block.iter().fold(0_u8, |sum, byte| sum.wrapping_add(*byte));
        block[LENGTH - 1] = sum.wrapping_neg();
        block
    }

    #[test]
    fn a_display_with_hdr_says_how_bright_it_gets() {
        let sound: &[u8] = &[0b001_00011, 9, 7, 7];
        let colors: &[u8] = &[0b111_00011, COLORIMETRY, 0b1100_0000, 0];
        let hdr: &[u8] = &[0b111_00110, HDR, 0b0000_1101, 1, 128, 96, 128];
        let with = |data: &[&[u8]]| brightness(&[edid(7, &[]), more(data)].concat());
        let bright = Brightness {
            most: Some(800),
            least: 20_157,
        };
        assert_eq!(with(&[sound, colors, hdr]), Some(bright));
        // It need not say how bright.
        let short: &[u8] = &[0b111_00011, HDR, 0b0000_0100, 1];
        assert_eq!(with(&[short, colors]), Some(Brightness::default()));
        assert_eq!(with(&[hdr]), None, "without the colors");
        assert_eq!(with(&[colors]), None);
        let hlg: &[u8] = &[0b111_00011, HDR, 0b0000_1001, 1];
        assert_eq!(with(&[colors, hlg]), None);
        // It ends before it says so.
        assert_eq!(with(&[colors, &[0b111_11111, HDR, 4, 1]]), None);
        assert_eq!(brightness(&edid(7, &[])), None);
    }
}
