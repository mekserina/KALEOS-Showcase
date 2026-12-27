// SPDX-License-Identifier: Apache-2.0 OR MIT

//! A driver receives a weaker copy of a capability and later loses it.
//!
//! Run with `cargo run -p kaleos-cap-model --example revoke`.

use kaleos_cap_model::{rights, CapabilityToken, CdtTable};

const KERNEL: u32 = 0;
const DRIVER: u32 = 5;
const HELPER: u32 = 16;
const UART: u32 = 1;

fn main() {
    let mut table: CdtTable<8> = CdtTable::new();

    let root = table
        .mint_root(rights::ALL, UART, KERNEL)
        .expect("table is empty");
    let driver = table
        .derive_child(root, rights::READ | rights::WRITE, DRIVER)
        .expect("read and write are part of the root's rights");
    let helper = table
        .derive_child(driver, rights::READ, HELPER)
        .expect("read is part of the driver's rights");
    println!("live capabilities: {}", table.alive_count());

    // A child cannot ask for more than its parent holds.
    let greedy = table.derive_child(helper, rights::WRITE, HELPER);
    println!("helper asks for write access: {greedy:?}");

    // A token is bound to one handle and one task.
    let key = [0x42u8; 32];
    let token = CapabilityToken::mint(&key, driver, DRIVER, UART);
    println!(
        "driver presents its token: {}",
        token.verify(&key, DRIVER, driver, UART)
    );
    println!(
        "helper presents the same token: {}",
        token.verify(&key, HELPER, driver, UART)
    );

    // Revoking the driver also revokes everything derived from it.
    let revoked = table
        .revoke(driver)
        .expect("the driver's capability is live");
    println!(
        "revoked {revoked}, helper still alive: {}",
        table.is_alive(helper)
    );

    // The freed slot is reused, but the old handle does not work on it.
    let next = table
        .derive_child(root, rights::READ, DRIVER)
        .expect("slots are free again");
    println!(
        "slot {} reused: old handle {}, new handle {}",
        next.index(),
        table.is_alive(driver),
        table.is_alive(next)
    );
}
