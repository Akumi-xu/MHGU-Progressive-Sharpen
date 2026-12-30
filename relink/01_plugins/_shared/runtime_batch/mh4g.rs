//! Recognize only the two GU 1.4.0 continuations observed with the
//! mh4g-monsters release on Relink a2f1aae. No writes to foreign handlers.
#![allow(dead_code)]

type Words<'a> = &'a dyn Fn(u32) -> u32;

fn code(p: u32, len: u32) -> bool {
    p & 3 == 0 && [(0x03000000, 0x04000000), (0xf0000000, 0xf1000000)]
        .iter().any(|&(lo, hi)| p >= lo && p <= hi - len)
}

fn matches(read: Words, p: u32, expected: &[u32]) -> bool {
    expected.iter().enumerate().all(|(i, &word)| read(p + 4 * i as u32) == word)
}

fn handler(read: Words, site: u32, tail: [u32; 2], calls: [u32; 2], len: u32) -> Option<u32> {
    if read(site) != 0xe51ff004 || !matches(read, site + 8, &tail) { return None; }
    let p = read(site + 4);
    (code(p, len) && matches(read, p, &[
        0xe92d503f, 0xed2d0b10, 0xe10f1000, 0xe92d0003, calls[0], 0xe3500000,
        0xe8bd0003, 0x0a000006, 0xe28d0040, calls[1], 0xe3500000, 0xecbd0b10,
        0xe8bd503f,
    ])).then_some(p)
}

// mh4g_core displaces two instructions BEFORE our cost site. Its ordinary
// branch replays both words, its alternate branch skips the whole cost block.
pub fn sharpening(read: Words, site: u32) -> bool {
    let Some(p) = handler(read, site, [0xe3e02000, 0xe3a03000],
                          [0xeb004bbf, 0xeb007c6c], 0xafc98) else { return false };
    matches(read, p + 0x34, &[
        0x1a00000d, 0xea000002, 0xe128f001, 0xecbd0b10, 0xe8bd503f,
        0xe3020520, 0xe1a05004, 0xe24dd004, 0xe52d0004, 0xe59f000c,
        0xe08f0000, 0xe5900000, 0xe58d0004, 0xe8bd8001, 0x000afc2c,
        0xe24dd004, 0xe52d0004, 0xe59f000c, 0xe08f0000, 0xe5900000,
        0xe58d0004, 0xe8bd8001, 0x000afc10,
    ]) && read(p + 0xafc90) == site + 8 && read(p + 0xafc94) == site + 0x110
}

// mh4g_gogmazios wraps the selector. Verify the complete return sequence
// and its relocated GU prologue before enabling the Runtime AROUND hook.
pub fn target(read: Words, site: u32) -> bool {
    let Some(p) = handler(read, site, [0xe1a05003, 0xe3017428],
                          [0xebffffdf, 0xeb0012a6], 0x3306c) else { return false };
    if !matches(read, p + 0x34, &[
        0x112fff1e, 0xea000002, 0xe128f001, 0xecbd0b10, 0xe8bd503f,
        0xe24dd004, 0xe52d0004, 0xe59f000c, 0xe08f0000, 0xe5900000,
        0xe58d0004, 0xe8bd8001, 0x0003300c,
    ]) { return false; }
    let original = read(p + 0x33068);
    code(original, 16) && matches(read, original, &[0xe92d4ff0, 0xe24dd01c, 0xe51ff004, site + 8])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignores_unmodified_entries_and_unrecognized_jump_targets() {
        for ptr in [0, 0x03000001, 0x03fffffc, 0x04000000, 0xf0fffffc, u32::MAX] {
            let words = [0xe51ff004, ptr, 0xe3e02000, 0xe3a03000];
            assert!(!sharpening(&|p| words[(p / 4) as usize], 0));
            let words = [0xe51ff004, ptr, 0xe1a05003, 0xe3017428];
            assert!(!target(&|p| words[(p / 4) as usize], 0));
        }
        assert!(!target(&|p| { assert_eq!(p, 0); 0xe92d4ff0 }, 0));
        assert!(!sharpening(&|p| { assert_eq!(p, 0); 0xe3020520 }, 0));
    }

    #[test]
    fn sharpening_requires_both_cost_paths() {
        let site = 0x4d67a8;
        let wrapper = 0xf0710000;
        let original = |p: u32| match p {
            a if (site..site+16).contains(&a) =>
                [0xe51ff004, wrapper, 0xe3e02000, 0xe3a03000][((a-site)/4) as usize],
            a if a == wrapper+0xafc90 => site+8,
            a if a == wrapper+0xafc94 => site+0x110,
            a => [
                0xe92d503f,0xed2d0b10,0xe10f1000,0xe92d0003,0xeb004bbf,0xe3500000,
                0xe8bd0003,0x0a000006,0xe28d0040,0xeb007c6c,0xe3500000,0xecbd0b10,
                0xe8bd503f,0x1a00000d,0xea000002,0xe128f001,0xecbd0b10,0xe8bd503f,
                0xe3020520,0xe1a05004,0xe24dd004,0xe52d0004,0xe59f000c,0xe08f0000,
                0xe5900000,0xe58d0004,0xe8bd8001,0x000afc2c,0xe24dd004,0xe52d0004,
                0xe59f000c,0xe08f0000,0xe5900000,0xe58d0004,0xe8bd8001,0x000afc10,
            ][((a-wrapper)/4) as usize],
        };
        assert!(sharpening(&original, site));
        for addr in [site+8, wrapper+16, wrapper+36, wrapper+72, wrapper+0xafc90, wrapper+0xafc94] {
            assert!(!sharpening(&|p| original(p) ^ u32::from(p==addr), site));
        }
    }

    #[test]
    fn rejects_another_monster_handler_or_wrong_resume_address() {
        let site = 0x2c6e14;
        let wrapper = 0xf0ad3538;
        let trampoline = 0x03e01770;
        let original = |p: u32| match p {
            a if (site..site+16).contains(&a) => [0xe51ff004,wrapper,0xe1a05003,0xe3017428][((a-site)/4) as usize],
            a if a == wrapper+0x33068 => trampoline,
            a if (trampoline..trampoline+16).contains(&a) => [0xe92d4ff0,0xe24dd01c,0xe51ff004,site+8][((a-trampoline)/4) as usize],
            a => [
                0xe92d503f,0xed2d0b10,0xe10f1000,0xe92d0003,0xebffffdf,0xe3500000,
                0xe8bd0003,0x0a000006,0xe28d0040,0xeb0012a6,0xe3500000,0xecbd0b10,
                0xe8bd503f,0x112fff1e,0xea000002,0xe128f001,0xecbd0b10,0xe8bd503f,
                0xe24dd004,0xe52d0004,0xe59f000c,0xe08f0000,0xe5900000,0xe58d0004,
                0xe8bd8001,0x0003300c,
            ][((a-wrapper)/4) as usize],
        };
        assert!(target(&original, site));
        for addr in [site+8, wrapper+16, wrapper+36, wrapper+100, trampoline+12] {
            assert!(!target(&|p| original(p) ^ u32::from(p==addr), site));
        }
    }
}
