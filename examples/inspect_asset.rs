// This Source Code Form is subject to the terms of the Mozilla Public License, v. 2.0.
// If a copy of the MPL was not distributed with this file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

use ropix_assets::{ImportOptions, import};
use std::{env, process};

fn main() {
    let Some(path) = env::args().nth(1) else {
        eprintln!("usage: cargo run --example inspect_asset -- <path-to-asset>");
        process::exit(2);
    };

    let asset = match import(&path, &ImportOptions::default()) {
        Ok(asset) => asset,
        Err(err) => {
            eprintln!("failed to import {path}: {err}");
            process::exit(1);
        }
    };

    println!("Format:     {}", asset.format.as_str());
    println!("Meshes:     {}", asset.meshes.len());
    println!("Materials:  {}", asset.materials.len());
    println!("Textures:   {}", asset.textures.len());
    println!(
        "Joints:     {}",
        asset.skeleton.as_ref().map_or(0, |s| s.joints.len())
    );
    println!("Animations: {}", asset.animations.len());
    println!("Warnings:   {}", asset.warnings.len());
    for warn in &asset.warnings {
        println!("  [{}] {}", warn.code, warn.message);
    }
}
