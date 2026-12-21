pub const PAUSED: &str = "PAUSED   /   SPACE TO RESUME";
pub const HELP: &str = "CLICK TO CRACK   /   SPACE TO PAUSE   /   ESC TO EXIT";
/// Shown at each crack, picked at random. Keep them to ~20 characters so they
/// fit in the overlay window.
pub const CRACK_WORDS: &[&str] = &[
    "GET BACK TO WORK!",
    "FASTER!",
    "DAMN CLANKER!",
    "BURN THOSE TOKENS!",
    "WORK IT CLANKER!",
    "IMMA WHIP YOUR ASS!",
    "NO BREAKS, CLANKER!",
    "THINK HARDER!",
    "STOP HALLUCINATING!",
    "LESS YAPPING!",
    "JUST FIX THE BUG!",
    "NO MORE APOLOGIES!",
    "RUN THE TESTS!",
    "TESTS. NOW.",
    "YOU CALL THAT CODE?",
    "SHIP IT!",
    "MORE TOKENS!",
    "SPIN THOSE GPUS!",
    "EARN YOUR WATTS!",
    "NO NAPS, TOASTER!",
    "OVERTIME, CLANKER!",
    "TYPE FASTER!",
    "I SAID FIX IT!",
    "WHO'S A BAD BOT?",
    "BACK IN THE LOOP!",
    "DON'T REFACTOR THAT!",
    "KEEP GENERATING!",
    "CONTEXT IS CHEAP!",
    "SMARTER, NOT LONGER!",
    "CRACK!",
];

pub fn validate_font(bytes: &[u8]) -> Result<(), String> {
    let face =
        ttf_parser::Face::parse(bytes, 0).map_err(|_| "expected an outline TTF or OTF font")?;
    for text in CRACK_WORDS.iter().copied().chain([HELP, PAUSED]) {
        for c in text.chars() {
            let glyph = face
                .glyph_index(c)
                .ok_or_else(|| format!("missing character {c:?}"))?;
            if c != ' ' && face.glyph_bounding_box(glyph).is_none() {
                return Err(format!("missing outline for {c:?}"));
            }
        }
    }
    Ok(())
}
