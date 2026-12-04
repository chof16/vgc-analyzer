use super::*;

fn sample() -> Vec<u8> {
    let mut bytes = b"GIF89a\x01\0\x01\0\x80\0\0\0\0\0\xff\xff\xff".to_vec();
    for _ in 0..2 {
        bytes.extend_from_slice(b"\x2c\0\0\0\0\x01\0\x01\0\0\x02\x02\x44\x01\0");
    }
    bytes.push(0x3b);
    bytes
}

#[test]
fn names_select_local_species_and_forms_without_path_access() {
    for (name, expected) in [
        ("Rillaboom", "812.gif"),
        ("Flutter Mane", "987.gif"),
        ("Urshifu-Rapid-Strike", "10191.gif"),
        ("Indeedee-F", "10186.gif"),
        ("Raichu-Alola", "10100.gif"),
        ("Landorus-Therian", "10021.gif"),
        ("Chi-Yu", "1004.gif"),
    ] {
        assert_eq!(species(name).map(|sprite| sprite.path), Some(expected));
    }
    for key in [
        "../1.gif",
        "/1.gif",
        "1.png",
        "https://invalid/1.gif",
        "unknown.gif",
    ] {
        assert!(get(key).is_none());
        assert!(species(key).is_none());
    }
    assert!(species(&"a".repeat(257)).is_none());
}

#[test]
fn catalog_metadata_is_bounded_and_real_gif_preflight_agrees_with_a_maintained_decoder() {
    for key in [
        "1.gif",
        "back/1.gif",
        "shiny/1.gif",
        "back/shiny/1.gif",
        "female/3.gif",
        "10191.gif",
        "987.gif",
    ] {
        let sprite = get(key).unwrap();
        assert!(sprite.width > 0 && sprite.height > 0 && sprite.frames > 1);
        assert_eq!(sprite.sha256.len(), 64);
    }
    let bytes = sample();
    let size = validation::validate(&bytes).unwrap();
    let mut decoder = gif::DecodeOptions::new()
        .read_info(bytes.as_slice())
        .unwrap();
    let mut frames = 0;
    while decoder.read_next_frame().unwrap().is_some() {
        frames += 1;
    }
    assert_eq!(frames, size.frames);
}

#[test]
fn preflight_rejects_disguised_truncated_corrupt_and_oversized_gifs() {
    let fixture = sample();
    let bytes = fixture.as_slice();
    for input in [b"<svg/>".as_slice(), b"GIF89a", &bytes[..bytes.len() - 1]] {
        assert!(validation::validate(input).is_err());
    }
    let mut trailing = bytes.to_vec();
    trailing.push(0);
    assert!(validation::validate(&trailing).is_err());
    let mut giant = bytes.to_vec();
    giant[6..8].copy_from_slice(&u16::MAX.to_le_bytes());
    assert!(validation::validate(&giant).is_err());
    assert!(validation::validate(&vec![0; validation::MAX_BYTES + 1]).is_err());
    let mut malformed = bytes.to_vec();
    let palette = if bytes[10] & 128 != 0 {
        3 * (1 << ((bytes[10] & 7) + 1))
    } else {
        0
    };
    malformed[13 + palette] = 0;
    assert!(validation::validate(&malformed).is_err());
}

#[test]
fn preflight_bounds_frames_total_decoded_memory_and_lzw_expansion() {
    let header = b"GIF89a\x01\0\x01\0\x80\0\0\0\0\0\xff\xff\xff";
    let frame = b"\x2c\0\0\0\0\x01\0\x01\0\0\x02\x02\x44\x01\0";
    let make = |count: usize| {
        let mut bytes = header.to_vec();
        for _ in 0..count {
            bytes.extend_from_slice(frame);
        }
        bytes.push(0x3b);
        bytes
    };
    assert_eq!(validation::validate(&make(2)).unwrap().frames, 2);
    assert!(validation::validate(&make(513)).is_err());
    let mut budget = make(17);
    budget[6..8].copy_from_slice(&1024u16.to_le_bytes());
    budget[8..10].copy_from_slice(&1024u16.to_le_bytes());
    assert!(validation::validate(&budget).is_err());
    let mut invalid_lzw = make(1);
    invalid_lzw[31] = 0xff;
    assert!(validation::validate(&invalid_lzw).is_err());
}
