#![no_std]
#![allow(unsafe_op_in_unsafe_fn, static_mut_refs)]
mod session;
use core::{
    mem::transmute,
    ptr::{read_volatile as rd, write_volatile as wr},
};
use forge::log::prelude::*;
use forge::patch::Patch;
use session::{Session, restore_amount};

static mut BASE: u32 = 0;
static mut ACTOR: u32 = 0;
static mut ROUND: Option<Session> = None;
static mut IN_NATIVE: bool = false;
static mut ROW: [u32; 6] = [0; 6];
static mut CHILDREN: [u32; 2] = [0; 2];
static mut SWITCH: u32 = 0;

#[unsafe(no_mangle)]
pub extern "C" fn gu_native_mod_switch_v1(command: u32) -> u32 {
    if command == 3 {
        return c"逐次磨刀".as_ptr() as u32;
    }
    unsafe {
        if SWITCH != 0 && matches!(command, 1 | 2) && command != SWITCH {
            let manager = r(BASE, 0x1885b58);
            let player = if manager == 0 {
                0
            } else {
                call(0x276278, manager)
            };
            // Stay with the policy that handled this action's item cost and recovery.
            if player == 0 || h(player, 0x250a) != 0x5a {
                ROUND = None;
                SWITCH = command;
            }
        }
        SWITCH
    }
}
unsafe fn r(p: u32, o: u32) -> u32 {
    rd((p + o) as *const u32)
}
unsafe fn h(p: u32, o: u32) -> u32 {
    rd((p + o) as *const u16) as u32
}
unsafe fn b(p: u32, o: u32) -> u32 {
    rd((p + o) as *const u8) as u32
}
unsafe fn f(p: u32, o: u32) -> f32 {
    rd((p + o) as *const f32)
}
unsafe fn call(off: u32, p: u32) -> u32 {
    let fun: unsafe extern "C" fn(u32) -> u32 = transmute(BASE + off);
    fun(p)
}
unsafe fn skill(p: u32, id: u32) -> bool {
    let fun: unsafe extern "C" fn(u32, u32) -> u32 = transmute(BASE + 0x2864c4);
    fun(p, id) != 0
}
unsafe fn allowed() -> bool {
    let slot = r(BASE, 0x1838d28);
    if slot == 0 {
        return false;
    }
    let fun: unsafe extern "C" fn(u32, u32, u32) -> u32 = transmute(BASE + 0x3a5ed0);
    fun(r(slot, 0), 5, 1) == 0
}

// Run GU's actual BLX ip (+2d67d0) for the first contact and the vanilla
// fallback alike. GU-Training checks the caller's LR before waiving the
// cost. The fifth argument is zero, paired with LR for the local POP below.
#[unsafe(naked)]
unsafe extern "C" fn charge(p: u32, item: u32, site: u32) -> u32 {
    core::arch::naked_asm!(
        "ldr ip, [r0]",
        "ldr ip, [ip, #0x360]",
        "mov r3, #0",
        "push {{r3, lr}}",
        "mov lr, r2",
        "mvn r2, #0",
        "bx lr",
    );
}

unsafe extern "C" fn finish_cost(p: u32, item: u32) -> u32 {
    let skip = IN_NATIVE
        && p == ACTOR
        && ROUND
            .as_ref()
            .is_some_and(|s| s.item == item && !s.needs_cost());
    if !skip {
        charge(p, item, BASE + 0x2d67d0);
    }
    // The displaced LDRH re-reads the item for GU's special-item branches.
    h(p, 0x2520)
}

unsafe extern "C" fn finish_amount(p: u32, total: u32) -> u32 {
    if IN_NATIVE && p == ACTOR {
        if let Some(s) = ROUND.as_mut().filter(|s| s.item == h(p, 0x2520)) {
            let remaining = s.settle(total, r(p, 0x2774), r(p, 0x2778));
            info!("[psharp] finish early={} applied={}", s.issued, remaining);
            return remaining;
        }
    }
    total
}

// Recreate the three displaced setup instructions and keep the original BL
// (including its LR) for other mods. A zero amount jumps straight to GU's
// maximum-sharpness and Protective Polish checks. SP stays 8-byte aligned.
#[unsafe(naked)]
unsafe extern "C" fn finish_setup() {
    core::arch::naked_asm!(
        "push {{r4, lr}}",
        "mov r0, r4",
        "bl {amount}",
        "mov r1, r0",
        "pop {{r4, lr}}",
        "mov r0, r4",
        "mov r2, #0",
        "mov r5, #0",
        "cmp r1, #0",
        "addeq lr, lr, #4",
        "bx lr",
        amount = sym finish_amount,
    );
}

// ARMv7 MOVW / MOVT ip, imm16. Relink allocates the ARM image at load time.
fn load_ip(target: u32) -> [u32; 2] {
    let imm = |v: u32| (v & 0xfff) | ((v & 0xf000) << 4);
    [0xe300c000 | imm(target), 0xe340c000 | imm(target >> 16)]
}

// Keep the borrowed command row alive across the native action handoff.
unsafe fn dodge(p: u32) -> bool {
    let pad = r(BASE, 0x2126888);
    if pad == 0 {
        return false;
    }
    let index = r(pad, 0x6b60);
    if index > 8 || r(pad + index * 0xb50, 0x1d0) & 0x4000 == 0 {
        return false;
    }
    let res = call(0x285f1c, p);
    if res == 0 || r(res, 0x68) == 0 {
        return false;
    }
    let rows = r(res, 0x74);
    if rows == 0 {
        return false;
    }
    let source = r(rows, 0);
    if source == 0 {
        return false;
    }
    let n = r(source, 8);
    let items = r(source, 20);
    if n > 48 || items == 0 {
        return false;
    }
    let mut count = 0;
    for i in 0..n {
        let child = r(items, i * 4);
        if child == 0 {
            continue;
        }
        let prop = r(child, 8);
        if prop == 0 {
            continue;
        }
        if h(prop, 0x64) == 1 && [6, 166].contains(&h(prop, 0x66)) && h(prop, 0x6a) == 0x8007 {
            if count == 2 {
                return false;
            }
            CHILDREN[count] = child;
            count += 1;
        }
    }
    if count == 0 {
        warn!("[psharp] no native dodge command");
        return false;
    }
    for i in 0..6 {
        ROW[i] = r(source, i as u32 * 4);
    }
    ROW[2] = count as u32;
    ROW[3] = count as u32;
    ROW[5] = CHILDREN.as_ptr() as u32;
    let mut saved = [0u32; 17];
    for i in 0..17 {
        saved[i] = r(p, 0x24a8 + i as u32 * 4);
    }
    let state = h(p, 0x2506);
    let action = h(p, 0x250a);
    wr((p + 0x24a8) as *mut u32, ROW.as_ptr() as u32);
    for o in (0x24b0..=0x24e8).step_by(4) {
        wr((p + o) as *mut u32, 0);
    }
    // Item actions suppress processed button flags. Forward this physical B press
    // only to the borrowed native dodge commands, then restore the input words.
    let mut input = [0u32; 4];
    for i in 0..4 {
        input[i] = r(p, 0x1414 + i as u32 * 4);
    }
    for i in 0..count {
        let key = r(r(CHILDREN[i], 8), 0x6c);
        if key < 128 {
            let at = p + 0x1414 + (key / 32) * 4;
            wr(at as *mut u32, r(at, 0) | (1 << (key % 32)));
        }
    }
    let stick = h(p, 0x1410);
    if stick <= 49 {
        wr((p + 0x1410) as *mut u16, 100);
        wr((p + 0x14a0) as *mut u32, r(p, 0xfec));
    } else {
        call(0x27f678, p);
    }
    call(0x2e9d54, p);
    wr((p + 0x1410) as *mut u16, stick as u16);
    for i in 0..4 {
        wr((p + 0x1414 + i as u32 * 4) as *mut u32, input[i]);
    }
    let changed = state != h(p, 0x2506) || action != h(p, 0x250a);
    if !changed {
        for i in 0..17 {
            wr((p + 0x24a8 + i as u32 * 4) as *mut u32, saved[i]);
        }
    } else if r(p, 0x24a8) == ROW.as_ptr() as u32 {
        wr((p + 0x24a8) as *mut u32, saved[0]);
    }
    if changed {
        info!("[psharp] cancel -> {}/{}", h(p, 0x2506), h(p, 0x250a));
    }
    changed
}

#[forge::hook(offset = 0x2d6634)]
fn sharpen(p: u32) {
    unsafe {
        if SWITCH != 2 || IN_NATIVE {
            original!(p);
            return;
        }
        let m = r(BASE, 0x1885b58);
        if p == 0 || m == 0 || call(0x276278, m) != p {
            original!(p);
            return;
        }
        let entering = b(p, 5) == 0;
        if entering || p != ACTOR {
            ACTOR = p;
            ROUND = None;
        }
        // Do not attach to an already-running action. GU might already have
        // consumed its item or applied the completion effect.
        IN_NATIVE = true;
        original!(p);
        IN_NATIVE = false;
        // A private weapon action may borrow 1:90 without running the GU
        // initializer. Leave that action's animation and item handling alone.
        if h(p, 0x2506) != 1 || h(p, 0x250a) != 0x5a || b(p, 5) != 1 {
            ROUND = None;
            return;
        }
        if entering {
            let fast = skill(p, 0x51) || skill(p, 0x115) || skill(p, 0x127);
            ROUND = Session::begin(
                h(p, 0x2520),
                b(p, 7),
                fast,
                skill(p, 0x52),
                b(p, 0x2b20) != 0,
            );
            if let Some(s) = ROUND.as_ref() {
                // GU uses byte 7 to select a native skip (1..3) or all four
                // contacts (4). Leave the jump flag and item RNG alone.
                wr((p + 7) as *mut u8, s.count as u8);
                info!(
                    "[psharp] begin item={} strokes={} total={}",
                    s.item, s.count, s.total
                );
            }
        }
        let Some(mut s) = ROUND.take() else { return };
        if s.item != h(p, 0x2520) {
            return;
        }
        for _ in 0..s.observe(f(p, 0x500)) {
            if !allowed() {
                break;
            }
            if s.needs_cost() {
                let result = charge(p, s.item, BASE + 0x2d67d0);
                if !s.record_cost(result) {
                    warn!("[psharp] consumption rejected {}", result);
                    break;
                }
            }
            let delta = s.commit();
            let applied = restore_amount(delta, r(p, 0x2774), r(p, 0x2778));
            if applied != 0 {
                let restore: unsafe extern "C" fn(u32, i32, u32) = transmute(BASE + 0x2ad288);
                restore(p, applied as i32, 0);
            }
            info!(
                "[psharp] stroke={}/{} delta={} applied={} sharp={}/{}",
                s.completed,
                s.count,
                delta,
                applied,
                r(p, 0x2774),
                r(p, 0x2778)
            );
        }
        if !dodge(p) {
            ROUND = Some(s);
        }
    }
}

#[path = "../../_shared/runtime_batch/mh4g.rs"]
mod mh4g;

#[forge::entry]
fn main() {
    unsafe {
        BASE = forge::mem::text_addr();
        let core = mh4g::sharpening(&|p| r(p, 0), BASE + 0x2d67a8);
        // We own only the GU action and its two local call sites. Neither
        // shared callee needs a particular third-party handler prologue.
        for (off, head) in [
            (0x2d6634, 0xe92d4830),
            (0x2d6638, 0xe24dd008),
            (0x2d67a8, 0xe3020520),
            (0x2d67ac, 0xe1a05004),
            (0x2d67b0, 0xe3e02000),
            (0x2d67b4, 0xe3a03000),
            (0x2d67b8, 0xe1b510b0),
            (0x2d67bc, 0xe5940000),
            (0x2d67c0, 0xe590c360),
            (0x2d67c4, 0xe3a00000),
            (0x2d67c8, 0xe58d0000),
            (0x2d67cc, 0xe1a00004),
            (0x2d67d0, 0xe12fff3c),
            (0x2d67d4, 0xe1d500b0),
            (0x2d67d8, 0xe35000fc),
            (0x2d6860, 0xe1a00004),
            (0x2d6864, 0xe3a02000),
            (0x2d6868, 0xe3a05000),
            (0x2d686c, 0xebff5a85),
            (0x2d6870, 0xe3020778),
        ] {
            if core && matches!(off, 0x2d67a8 | 0x2d67ac) { continue; }
            if r(BASE, off) != head {
                error!(
                    "[psharp] incompatible function {:x}: {:08X}",
                    off,
                    r(BASE, off)
                );
                return;
            }
        }
        let [lo, hi] = load_ip(finish_cost as *const () as u32);
        let cost = [
            lo, hi, 0xe1a00004, // mov r0,r4   (player, item already in r1)
            0xe12fff3c, // blx ip      (finish_cost)
            0xea000001, // b +2d67d8   (original alchemy check)
            0xe12fff3c, // blx ip      (original cost call, entered by charge)
            0xe8bd8008, // pop {r3,pc} (fifth argument and return to charge's caller)
        ];
        let [lo, hi] = load_ip(finish_setup as *const () as u32);
        let heal = [lo, hi, 0xe12fff3c]; // blx ip, returns to the native BL
        let patches = [
            Patch::new(
                BASE + 0x2d67bc,
                &transmute::<[u32; 7], [u8; 28]>(cost),
                true,
            ),
            Patch::new(
                BASE + 0x2d6860,
                &transmute::<[u32; 3], [u8; 12]>(heal),
                true,
            ),
        ];
        if !patches.iter().all(Patch::enabled) {
            error!("[psharp] inactive: GU sharpening site already in use");
            return;
        }
        core::mem::forget(patches);
        forge::install_hook!(BASE, sharpen);
        SWITCH = 2;
        if core { info!("[psharp] preserved mh4g_core sharpening branches"); }
        info!("[psharp] loaded v0.4 finish sites=2 shared hooks=0");
    }
}
