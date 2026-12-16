//! Physical keys on the wire are PC set 1 with bit 8 for the E0 prefix.
//! The receiving keyboard layout produces text. Command maps to Ctrl and
//! Control to the Windows key. Two Macs round-trip through the same table.
pub fn supported(s: u16) -> bool {
    matches!(s,1..=0x53|0x56..=0x58|0x11c|0x11d|0x135|0x138|0x147..=0x153|0x15b..=0x15d)
}

#[cfg(any(test, target_os = "macos"))]
const TABLE: &[(u16, u16)] = &[
    (1, 53),
    (2, 18),
    (3, 19),
    (4, 20),
    (5, 21),
    (6, 23),
    (7, 22),
    (8, 26),
    (9, 28),
    (10, 25),
    (11, 29),
    (12, 27),
    (13, 24),
    (14, 51),
    (15, 48),
    (16, 12),
    (17, 13),
    (18, 14),
    (19, 15),
    (20, 17),
    (21, 16),
    (22, 32),
    (23, 34),
    (24, 31),
    (25, 35),
    (26, 33),
    (27, 30),
    (28, 36),
    (29, 55),
    (30, 0),
    (31, 1),
    (32, 2),
    (33, 3),
    (34, 5),
    (35, 4),
    (36, 38),
    (37, 40),
    (38, 37),
    (39, 41),
    (40, 39),
    (41, 50),
    (42, 56),
    (43, 42),
    (44, 6),
    (45, 7),
    (46, 8),
    (47, 9),
    (48, 11),
    (49, 45),
    (50, 46),
    (51, 43),
    (52, 47),
    (53, 44),
    (54, 60),
    (55, 67),
    (56, 58),
    (57, 49),
    (58, 57),
    (59, 122),
    (60, 120),
    (61, 99),
    (62, 118),
    (63, 96),
    (64, 97),
    (65, 98),
    (66, 100),
    (67, 101),
    (68, 109),
    (69, 71),
    (71, 89),
    (72, 91),
    (73, 92),
    (74, 78),
    (75, 86),
    (76, 87),
    (77, 88),
    (78, 69),
    (79, 83),
    (80, 84),
    (81, 85),
    (82, 82),
    (83, 65),
    (86, 10),
    (87, 103),
    (88, 111),
    (0x11c, 76),
    (0x11d, 54),
    (0x135, 75),
    (0x138, 61),
    (0x147, 115),
    (0x148, 126),
    (0x149, 116),
    (0x14b, 123),
    (0x14d, 124),
    (0x14f, 119),
    (0x150, 125),
    (0x151, 121),
    (0x152, 114),
    (0x153, 117),
    (0x15b, 59),
    (0x15c, 62),
];
#[cfg(any(test, target_os = "macos"))]
pub fn from_mac(key: u16) -> Option<u16> {
    TABLE.iter().find(|x| x.1 == key).map(|x| x.0)
}
#[cfg(any(test, target_os = "macos"))]
pub fn to_mac(scan: u16) -> Option<u16> {
    TABLE.iter().find(|x| x.0 == scan).map(|x| x.1)
}
// macOS reports one flag for each pair of physical modifiers. Track
// which side is down so releasing either side preserves its partner.
#[cfg(any(test, target_os = "macos"))]
const MODIFIERS: [(u16, u16, u64); 5] = [
    (56, 60, 1 << 17),
    (59, 62, 1 << 18),
    (58, 61, 1 << 19),
    (54, 55, 1 << 20),
    (57, 57, 1 << 16),
];

#[cfg(any(test, target_os = "macos"))]
pub fn modifier_down(key: u16, flags: u64, held: bool) -> bool {
    MODIFIERS
        .iter()
        .any(|&(a, b, mask)| (key == a || key == b) && flags & mask != 0 && (a == b || !held))
}

#[cfg(any(test, target_os = "macos"))]
#[derive(Default, Clone, Copy)]
pub struct Modifiers(u16);

#[cfg(any(test, target_os = "macos"))]
impl Modifiers {
    pub fn change(&mut self, key: u16, down: bool) -> u64 {
        if (54..=62).contains(&key) {
            let bit = 1 << (key - 54);
            if down {
                self.0 |= bit
            } else {
                self.0 &= !bit
            }
        }
        let mut flags = 0;
        for (a, b, mask) in MODIFIERS {
            if self.0 & ((1 << (a - 54)) | (1 << (b - 54))) != 0 {
                flags |= mask;
            }
        }
        flags
    }
}

#[test]
fn physical_keys_round_trip() {
    for &(s, m) in TABLE {
        assert!(supported(s));
        assert_eq!(from_mac(m), Some(s));
        assert_eq!(to_mac(s), Some(m))
    }
    assert_eq!(from_mac(55), Some(29));
    assert_eq!(to_mac(1), Some(53));
}
