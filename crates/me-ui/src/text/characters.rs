pub(crate) fn is_visible(ch: char) -> bool { !ch.is_whitespace() && !is_format_control(ch) }

pub(crate) fn is_variation_selector(ch: char) -> bool { matches!(ch, '\u{fe00}'..='\u{fe0f}' | '\u{e0100}'..='\u{e01ef}' | '\u{180b}'..='\u{180d}' | '\u{180f}') }

pub(crate) fn is_format_control(ch: char) -> bool {
    (ch.is_control() && ch != '\t') || is_variation_selector(ch)
        || matches!(ch, '\u{00ad}' | '\u{061c}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{e0000}'..='\u{e007f}')
}
