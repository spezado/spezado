// SPDX-License-Identifier: AGPL-3.0-or-later
//! Embeds the web app, which `pnpm build` writes to `web/`.

fn main() {
    kernoid_embed::build::folder("web", "web");
}
