// SPDX-License-Identifier: AGPL-3.0-or-later
//! A photo of a till receipt, from the archive to what is read from it.

use spezado_receipts::{Receipts, Sha256Hash, Vat};

/// A picture of the synthetic receipt of a made-up shop.
const PHOTO: &[u8] = include_bytes!("data/receipt.jpg");
const WEEK: u64 = 7 * 24 * 60 * 60 * 1000;

#[test]
fn a_photo_is_read_found_and_kept() {
    let folder = std::env::temp_dir().join(format!("spezado-receipts-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let hash = Sha256Hash::of(PHOTO);
    let later =
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64 + 2 * WEEK;
    {
        let mut receipts = Receipts::open(&folder, [7; 32]).unwrap();
        let space = receipts.space("books").unwrap();
        receipts.take(&space, "photo.jpg", "image/jpeg", PHOTO).unwrap();
        let started = std::time::Instant::now();
        let reading = receipts.read(&space, &hash, &[19, 7]).unwrap().expect("read");
        println!("{:?}: {reading:?}", started.elapsed());
        assert_eq!(reading.date.as_deref(), Some("2026-11-04"));
        assert_eq!(reading.total, Some((1239, "EUR".into())));
        assert_eq!(reading.vat, [Vat { rate: 19, gross: 390 }, Vat { rate: 7, gross: 849 }]);
        assert!(reading.issuer.is_some_and(|i| i.contains("Sonnenkorn")));
        assert!(!reading.invoice);
        receipts.keep(&space, &hash, "kept until 2034-12-31").unwrap();
        receipts.take(&space, "note.jpg", "image/jpeg", b"\xff\xd8\xff not a picture").unwrap();
        assert_eq!(receipts.read(&space, &Sha256Hash::of(b"\xff\xd8\xff not a picture"), &[]).unwrap(), None);
    }
    // Opened again: the same space, found by a word; what is not locked goes after a week, what is locked stays.
    let mut receipts = Receipts::open(&folder, [7; 32]).unwrap();
    let space = receipts.space("books").unwrap();
    assert!(receipts.search(&space, "laugenbrezel").unwrap().contains_key(&hash));
    assert!(receipts.search(&space, "currywurst").unwrap().is_empty());
    assert_eq!(receipts.sweep(&space, later).unwrap(), 1);
    assert!(receipts.holds(&space, &hash).unwrap());
    assert!(Receipts::open(&folder, [8; 32]).is_err(), "encrypted");
    std::fs::remove_dir_all(&folder).unwrap();
}
