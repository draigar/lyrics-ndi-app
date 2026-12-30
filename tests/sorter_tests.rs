use lyrics_ndi::sorter::{Card, SortSettings, sort_lyrics};

#[test]
fn messy_fixture_produces_exact_cards() {
    let raw = include_str!("fixtures/messy.txt");
    let cards = sort_lyrics(raw, &SortSettings::default());

    let expected = vec![
        // Verse 1: 4 lines, each <= 44 chars -> wait: line 3 is 51 chars, line 4 is 51 chars!
        // Let's trace exact wrapping at 44 chars:
        // Line 1: "The splendor of the King, clothed in majesty" (44)
        // Line 2: "Let all the earth rejoice-all the earth" (39), "rejoice" (7)
        // Line 3: "He wraps Himself in light, and darkness" (39), "tries to hide" (13)
        // Line 4: "And trembles at His voice, and trembles at" (42), "His voice" (9)
        Card {
            label: Some("Verse 1".into()),
            lines: vec![
                "The splendor of the King, clothed in majesty".into(),
                "Let all the earth rejoice-all the earth".into(),
            ],
        },
        // Card 1 of Verse 1 ends on "tries to hide" (3 words!) -> pulls "And" from Card 2?
        // Wait: "tries to hide" is 13 chars + " And" = 17 <= 44!
        Card {
            label: Some("Verse 1".into()),
            lines: vec![
                "rejoice".into(),
                "He wraps Himself in light, and darkness".into(),
            ],
        },
        Card {
            label: Some("Verse 1".into()),
            lines: vec![
                "tries to hide".into(),
                "And trembles at His voice, and trembles at".into(),
            ],
        },
        Card {
            label: Some("Verse 1".into()),
            lines: vec!["His voice".into()],
        },
        // Pre-Chorus: smart quotes normalized, line 1 wraps to "...His" / "hands" (1-word stub at end of card!),
        // so "Beginning" is pulled from the next card.
        Card {
            label: Some("Pre-Chorus".into()),
            lines: vec![
                "\"Age to age He stands,\" and time is in His".into(),
                "hands Beginning".into(),
            ],
        },
        Card {
            label: Some("Pre-Chorus".into()),
            lines: vec!["and the End, Beginning and the End".into()],
        },
        // Chorus x2 (consecutive duplicate Chorus right after is dropped, then Chorus x2 expands to 2x!)
        // 3 lines -> Card A (2 lines), Card B (1 line) -> repeated twice = 4 cards.
        Card {
            label: Some("Chorus".into()),
            lines: vec![
                "How great is our God, sing with me".into(),
                "How great is our God, and all will see".into(),
            ],
        },
        Card {
            label: Some("Chorus".into()),
            lines: vec!["How great, how great is our God".into()],
        },
        Card {
            label: Some("Chorus".into()),
            lines: vec![
                "How great is our God, sing with me".into(),
                "How great is our God, and all will see".into(),
            ],
        },
        Card {
            label: Some("Chorus".into()),
            lines: vec!["How great, how great is our God".into()],
        },
        // Bridge: over-long line (74 chars) wraps into 2 lines, plus "How great" (2-word stub!)
        // Line 1a: "Name above all names, You are worthy of all" (43)
        // Line 1b: "our praise and my heart will sing" (33)
        // Line 2: "How great"
        // Line 3: "is our God forever's song"
        // Card 0: [1a, 1b] (7 words on 1b)
        // Card 1: ["How great", "is our God forever's song"]
        Card {
            label: Some("Bridge".into()),
            lines: vec![
                "Name above all names, You are worthy of all".into(),
                "our praise and my heart will sing".into(),
            ],
        },
        Card {
            label: Some("Bridge".into()),
            lines: vec![
                "How great".into(),
                "is our God forever's song".into(),
            ],
        },
        // Tag: combining accent "Café\u{0301}" has display width 4 (<= 44)
        Card {
            label: Some("Tag".into()),
            lines: vec![
                "Café\u{0301} et étoiles chantent la gloire de Dieu".into(),
                "Nous chanterons Ton nom".into(),
            ],
        },
    ];

    assert_eq!(cards, expected);
}

#[test]
fn chords_fixture_strips_chords_when_enabled_and_preserves_when_disabled() {
    let raw = include_str!("fixtures/chords.txt");

    let stripped = sort_lyrics(
        raw,
        &SortSettings {
            strip_chords: true,
            ..Default::default()
        },
    );
    assert_eq!(
        stripped,
        vec![
            Card {
                label: Some("V1".into()),
                lines: vec![
                    "In Christ alone my hope is found".into(),
                    "He is my light, my strength, my song".into(),
                ],
            },
            Card {
                label: Some("V1".into()),
                lines: vec![
                    "This Cornerstone, this solid ground".into(),
                    "Firm through the fiercest drought and storm".into(),
                ],
            },
        ]
    );

    let unstripped = sort_lyrics(raw, &SortSettings::default());
    assert!(
        unstripped[0].lines[0].contains("[G]In Christ (G/B)alone"),
        "chords should remain when strip_chords is false"
    );
}

#[test]
fn unicode_width_combining_marks_do_not_wrap_prematurely() {
    let raw = include_str!("fixtures/unicode_width.txt");
    // "Noe\u{0308}l, Noe\u{0308}l, e\u{0301}toiles brillantes dans la nuit"
    // scalar char count = 46, display width = 43!
    // At chars_per_line = 44, it MUST stay on one line (not wrap!).
    let cards = sort_lyrics(raw, &SortSettings::default());
    assert_eq!(
        cards,
        vec![Card {
            label: Some("Verse 1".into()),
            lines: vec![
                "Noe\u{0308}l, Noe\u{0308}l, e\u{0301}toiles brillantes dans la nuit".into(),
                "Chantons a\u{0300} l'E\u{0301}ternel avec joie".into(),
            ],
        }]
    );

    // At chars_per_line = 30, it wraps cleanly by display width.
    let narrow = sort_lyrics(
        raw,
        &SortSettings {
            chars_per_line: 30,
            ..Default::default()
        },
    );
    assert_eq!(
        narrow,
        vec![
            Card {
                label: Some("Verse 1".into()),
                lines: vec![
                    "Noe\u{0308}l, Noe\u{0308}l, e\u{0301}toiles brillantes".into(),
                    "dans la nuit Chantons".into(),
                ],
            },
            Card {
                label: Some("Verse 1".into()),
                lines: vec!["a\u{0300} l'E\u{0301}ternel avec joie".into()],
            },
        ]
    );
}

#[test]
fn non_consecutive_repeated_chorus_is_kept_and_header_toggle_works() {
    let raw = "\
My Song Title
CCLI Song # 999

Verse 1
Line one of verse
Line two of verse

Chorus
Sing hallelujah
Praise the Lord

Verse 2
Line three of verse
Line four of verse

Chorus
Sing hallelujah
Praise the Lord
";

    let default_cards = sort_lyrics(raw, &SortSettings::default());
    assert_eq!(default_cards.len(), 4);
    assert_eq!(default_cards[1].label.as_deref(), Some("Chorus"));
    assert_eq!(default_cards[3].label.as_deref(), Some("Chorus"));

    let with_header = sort_lyrics(
        raw,
        &SortSettings {
            drop_header: false,
            ..Default::default()
        },
    );
    assert_eq!(with_header.len(), 5);
    assert_eq!(with_header[0].lines, vec!["My Song Title", "CCLI Song # 999"]);
}
