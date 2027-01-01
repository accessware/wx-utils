//! Whether the keyboard layout in use can press a chord at all, which US key a key sits on, and
//! what key name the active layout shows for a US punctuation key.
//!
//! A chord names a key by the character it types without Shift. A punctuation character can live
//! anywhere on another layout, or only behind Shift, as `;` does on a Finnish keyboard; a chord on
//! it then matches no key event, and the list says so rather than showing a shortcut that does
//! nothing. An app can instead match such a chord by the key's place, with [`us_punctuation_at`],
//! and display the key the user's layout puts there with [`display_chord`] or
//! [`display_key_name`].

use std::borrow::Cow;

#[cfg(windows)]
use key_chord::wx;

use super::KeyChord;

/// The punctuation a US keyboard types without Shift, by the PC scan code of its key.
const US_PUNCTUATION: [(u16, char); 11] = [
	(0x0C, '-'),
	(0x0D, '='),
	(0x1A, '['),
	(0x1B, ']'),
	(0x27, ';'),
	(0x28, '\''),
	(0x29, '`'),
	(0x2B, '\\'),
	(0x33, ','),
	(0x34, '.'),
	(0x35, '/'),
];

/// The keys wxMSW reports by the character they type rather than by a fixed key code.
#[cfg(windows)]
const OEM_KEYS: [u16; 13] = {
	use windows::Win32::UI::Input::KeyboardAndMouse::{
		VK_OEM_1, VK_OEM_2, VK_OEM_3, VK_OEM_4, VK_OEM_5, VK_OEM_6, VK_OEM_7, VK_OEM_8, VK_OEM_102, VK_OEM_COMMA,
		VK_OEM_MINUS, VK_OEM_PERIOD, VK_OEM_PLUS,
	};
	[
		VK_OEM_1.0,
		VK_OEM_PLUS.0,
		VK_OEM_COMMA.0,
		VK_OEM_MINUS.0,
		VK_OEM_PERIOD.0,
		VK_OEM_2.0,
		VK_OEM_3.0,
		VK_OEM_4.0,
		VK_OEM_5.0,
		VK_OEM_6.0,
		VK_OEM_7.0,
		VK_OEM_8.0,
		VK_OEM_102.0,
	]
};

/// Linux numbers keys by their evdev code plus 8, and evdev codes are PC scan codes for these keys.
#[cfg(all(unix, not(target_os = "macos")))]
const X11_KEYCODE_OFFSET: u32 = 8;

#[cfg(any(windows, all(unix, not(target_os = "macos"))))]
fn us_punctuation_for_scan_code(scan_code: u32) -> Option<char> {
	US_PUNCTUATION.iter().find(|&&(scan, _)| u32::from(scan) == scan_code).map(|&(_, ch)| ch)
}

/// The punctuation the key behind a key event types on a US keyboard without Shift, or `None` for
/// any other key. `raw_key_flags` is the event's `get_raw_key_flags()`.
///
/// Match a chord on this when the key's own character matches nothing. On a Hungarian keyboard
/// the key where a US one has `;` types `é`, so a `;` shortcut can't be pressed by its character;
/// by its place it can. GTK reports `Shift+,` as `<`, so `Shift+,` needs it on any layout. Letters,
/// digits and named keys never come back, so a layout's own letters stay letters.
///
/// The flags hold the scan code on Windows and the hardware key code on Linux. macOS reports keys
/// by the characters the layout gives them and moves a menu's shortcuts to match, so there is
/// nothing to look up and this is always `None`.
#[must_use]
#[cfg_attr(
	target_os = "macos",
	allow(clippy::missing_const_for_fn, reason = "only macOS's body could be const, and the others look the key up")
)]
pub fn us_punctuation_at(raw_key_flags: u32) -> Option<char> {
	#[cfg(windows)]
	{
		// The extended bit marks the numeric keypad's `/` and Enter, which share their scan codes with the main keys.
		if raw_key_flags & (1 << 24) != 0 {
			return None;
		}
		us_punctuation_for_scan_code((raw_key_flags >> 16) & 0xFF)
	}
	#[cfg(all(unix, not(target_os = "macos")))]
	{
		us_punctuation_for_scan_code(raw_key_flags.checked_sub(X11_KEYCODE_OFFSET)?)
	}
	#[cfg(not(any(windows, all(unix, not(target_os = "macos")))))]
	{
		let _ = raw_key_flags;
		None
	}
}

/// Whether `chord`'s key is one [`us_punctuation_at`] can return, so an app that matches by place
/// can always press it.
#[cfg(any(windows, test))]
fn is_us_punctuation(chord: &KeyChord) -> bool {
	chord.key().as_char().is_some_and(|ch| US_PUNCTUATION.iter().any(|&(_, us)| us == ch))
}

/// The key name to show on the active keyboard layout for a US punctuation key.
///
/// Returns `key` unchanged for letters, digits, named keys, non-US punctuation, any punctuation
/// key the active layout already types unshifted (since direct matches win over
/// [`us_punctuation_at`] fallbacks), and any US position holding an ASCII letter or digit (since
/// fallbacks never override those). On non-Windows platforms this currently returns `key`
/// unchanged.
#[must_use]
pub fn display_key_name(key: &str) -> Cow<'_, str> {
	key_name_with(key, layout_char)
}

/// Formats `chord` for display with its US punctuation key replaced by the character the active
/// keyboard layout puts at that key's place.
///
/// Uses the same rules as [`display_key_name`]; modifiers follow
/// [`KeyChord::to_platform_string`].
#[must_use]
pub fn display_chord(chord: &KeyChord) -> String {
	display_chord_with(chord, layout_char)
}

fn display_chord_with(chord: &KeyChord, layout_char: impl FnMut(char) -> Option<char>) -> String {
	let displayed = chord.to_platform_string();
	let key = chord.key().to_string();
	let key_label = key_name_with(&key, layout_char);
	if key_label == key {
		displayed
	} else {
		displayed.strip_suffix(&key).map_or_else(|| displayed.clone(), |prefix| format!("{prefix}{key_label}"))
	}
}

fn key_name_with(key: &str, mut layout_char: impl FnMut(char) -> Option<char>) -> Cow<'_, str> {
	let mut chars = key.chars();
	let (Some(us), None) = (chars.next(), chars.next()) else {
		return Cow::Borrowed(key);
	};
	if !US_PUNCTUATION.iter().any(|&(_, punctuation)| punctuation == us) {
		return Cow::Borrowed(key);
	}
	let Some(mapped) = layout_char(us) else {
		return Cow::Borrowed(key);
	};
	if mapped.is_control() || mapped.is_whitespace() || mapped.is_ascii_alphanumeric() || mapped == us {
		return Cow::Borrowed(key);
	}
	Cow::Owned(uppercase_key(mapped).to_string())
}

/// Uppercase single letters while keeping multi-character uppercase mappings (such as `ß`) intact.
fn uppercase_key(ch: char) -> char {
	if !ch.is_alphabetic() {
		return ch;
	}
	let mut upper = ch.to_uppercase();
	match (upper.next(), upper.next()) {
		(Some(upper), None) => upper,
		_ => ch,
	}
}

#[cfg(windows)]
fn layout_char(us: char) -> Option<char> {
	use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayout;
	// SAFETY: takes only a thread, 0 being this one, and reads its layout.
	let hkl = unsafe { GetKeyboardLayout(0) };
	if hkl.0.is_null() {
		return None;
	}
	layout_char_for_hkl(us, hkl)
}

#[cfg(windows)]
fn layout_char_for_hkl(us: char, hkl: windows::Win32::UI::Input::KeyboardAndMouse::HKL) -> Option<char> {
	use windows::Win32::UI::Input::KeyboardAndMouse::{MAPVK_VK_TO_CHAR, MAPVK_VSC_TO_VK_EX, MapVirtualKeyExW};
	let scan = US_PUNCTUATION.iter().find(|&&(_, punctuation)| punctuation == us).map(|&(scan, _)| scan)?;
	// Direct character matches win over US scan-code fallbacks when keys are pressed.
	let has_direct_oem = OEM_KEYS.into_iter().any(|vk| {
		// SAFETY: only looks a key up in `hkl`, a layout Windows gave out.
		let mapped = unsafe { MapVirtualKeyExW(u32::from(vk), MAPVK_VK_TO_CHAR, Some(hkl)) };
		mapped != 0
			&& mapped & 0x8000_0000 == 0
			&& mapped <= 0xFF
			&& u8::try_from(mapped).ok().map(char::from) == Some(us)
	});
	if has_direct_oem {
		return Some(us);
	}
	// SAFETY: only looks keys up in `hkl`, a layout Windows gave out.
	unsafe {
		let vk = MapVirtualKeyExW(u32::from(scan), MAPVK_VSC_TO_VK_EX, Some(hkl));
		if vk == 0 {
			return None;
		}
		let mapped = MapVirtualKeyExW(vk, MAPVK_VK_TO_CHAR, Some(hkl));
		if mapped == 0 {
			return None;
		}
		// Bit 31 marks a dead key; the character printed on the key cap is in the low bits.
		char::from_u32(mapped & 0x7FFF_FFFF).filter(|ch| !ch.is_control())
	}
}

#[cfg(not(windows))]
const fn layout_char(_us: char) -> Option<char> {
	None
}

/// Whether some key on the current layout reports `chord`'s key, so pressing it with the chord's
/// modifiers can match. Only punctuation is checked; letters, digits and named keys are always
/// there. With `by_place`, the app also matches by [`us_punctuation_at`], so US punctuation is
/// always there too.
#[cfg(windows)]
pub fn is_typable(chord: &KeyChord, by_place: bool) -> bool {
	use windows::Win32::UI::Input::KeyboardAndMouse::{MAPVK_VK_TO_CHAR, MAPVK_VK_TO_VSC, MapVirtualKeyW};
	if !is_punctuation(chord) || (by_place && is_us_punctuation(chord)) {
		return true;
	}
	// The key code wxMSW gives the key: its unshifted character, nothing for a dead key, and for
	// a character outside Latin-1 the one the same key types on a US layout.
	let key_code = |vk: u16| {
		// SAFETY: only looks a key up in the layout in use.
		let mapped = unsafe { MapVirtualKeyW(u32::from(vk), MAPVK_VK_TO_CHAR) };
		if mapped == 0 || mapped & 0x8000_0000 != 0 {
			return None;
		}
		if mapped <= 0xFF {
			return i32::try_from(mapped).ok();
		}
		// SAFETY: as above.
		let us = us_punctuation_for_scan_code(unsafe { MapVirtualKeyW(u32::from(vk), MAPVK_VK_TO_VSC) })?;
		Some(us as i32)
	};
	OEM_KEYS.into_iter().filter_map(key_code).filter_map(wx::key_from_code).any(|key| key == chord.key())
}

/// Other platforms report a key by the character it types, so a chord there is never stranded on
/// a key the layout lacks.
#[cfg(not(windows))]
pub const fn is_typable(_chord: &KeyChord, _by_place: bool) -> bool {
	true
}

/// Leaves out `*` and `+`, which the numeric keypad types without Shift on any layout.
#[cfg(windows)]
fn is_punctuation(chord: &KeyChord) -> bool {
	chord.key().as_char().is_some_and(|ch| !ch.is_ascii_alphanumeric() && !matches!(ch, '*' | '+'))
}

#[cfg(test)]
mod tests {
	use super::*;

	/// Raw flags as Windows gives them: a repeat count of 1 and the scan code in bits 16 to 23.
	#[cfg(windows)]
	fn flags(scan_code: u32, extended: bool) -> u32 {
		1 | (scan_code << 16) | (u32::from(extended) << 24)
	}

	#[cfg(windows)]
	#[test]
	fn the_key_where_hungarian_has_e_acute_is_the_us_semicolon() {
		assert_eq!(us_punctuation_at(flags(0x27, false)), Some(';'));
		assert_eq!(us_punctuation_at(flags(0x28, false)), Some('\''));
		assert_eq!(us_punctuation_at(flags(0x1B, false)), Some(']'));
		assert_eq!(us_punctuation_at(flags(0x33, false)), Some(','));
	}

	#[cfg(windows)]
	#[test]
	fn letters_digits_and_the_keypad_are_not_punctuation() {
		assert_eq!(us_punctuation_at(flags(0x10, false)), None, "Q");
		assert_eq!(us_punctuation_at(flags(0x02, false)), None, "1");
		assert_eq!(us_punctuation_at(flags(0x35, true)), None, "the keypad's /");
		assert_eq!(us_punctuation_at(flags(0x56, false)), None, "the key a US keyboard lacks");
		assert_eq!(us_punctuation_at(0), None);
	}

	#[cfg(all(unix, not(target_os = "macos")))]
	#[test]
	fn linux_hardware_codes_are_evdev_codes_plus_eight() {
		assert_eq!(us_punctuation_at(59), Some(','));
		assert_eq!(us_punctuation_at(60), Some('.'));
		assert_eq!(us_punctuation_at(47), Some(';'));
		assert_eq!(us_punctuation_at(48), Some('\''));
		assert_eq!(us_punctuation_at(24), None, "Q");
		assert_eq!(us_punctuation_at(3), None);
	}

	#[cfg(target_os = "macos")]
	#[test]
	fn macos_never_looks_a_key_up() {
		assert_eq!(us_punctuation_at(0x2B), None);
	}

	#[cfg(windows)]
	#[test]
	fn letters_and_named_keys_are_never_checked() {
		assert!(is_typable(&KeyChord::new("Q").ctrl(), false));
		assert!(is_typable(&KeyChord::new("F5").ctrl(), false));
		assert!(is_typable(&KeyChord::new("Space"), false));
	}

	#[cfg(windows)]
	#[test]
	fn a_comma_is_on_the_keyboard() {
		assert!(is_typable(&KeyChord::new(",").ctrl(), false));
	}

	#[cfg(windows)]
	#[test]
	fn the_keypads_times_and_plus_are_on_the_keyboard() {
		assert!(is_typable(&KeyChord::new("*").ctrl(), false));
		assert!(is_typable(&KeyChord::new("+").ctrl(), false));
	}

	/// A US layout, which these tests assume, types `:` only with Shift, as a Finnish one does `;`.
	#[cfg(windows)]
	#[test]
	fn a_character_behind_shift_is_not() {
		assert!(!is_typable(&KeyChord::new(":").ctrl(), false));
		assert!(!is_typable(&KeyChord::new(":").ctrl(), true), "no US key types : without Shift");
	}

	#[test]
	fn us_punctuation_is_always_there_when_matched_by_place() {
		assert!(is_us_punctuation(&KeyChord::new(";").ctrl()));
		assert!(is_us_punctuation(&KeyChord::new(",").shift()));
		assert!(!is_us_punctuation(&KeyChord::new(":").ctrl()));
		assert!(!is_us_punctuation(&KeyChord::new("F5").ctrl()));
	}

	#[test]
	fn display_key_and_chord_map_us_punctuation_through_the_active_layout() {
		let german = |ch: char| match ch {
			';' => Some('ö'),
			'\'' => Some('ä'),
			'-' => Some('ß'),
			'=' => Some('´'),
			'\\' => Some('#'),
			_ => Some(ch),
		};
		assert_eq!(key_name_with("'", german), "Ä");
		assert_eq!(key_name_with(";", german), "Ö");
		assert_eq!(key_name_with("-", german), "ß");
		assert_eq!(key_name_with("=", german), "´");
		assert_eq!(key_name_with("\\", german), "#");
		let ctrl_a_umlaut = if cfg!(target_os = "macos") { "Cmd+Ä" } else { "Ctrl+Ä" };
		assert_eq!(display_chord_with(&KeyChord::new("'").ctrl(), german), ctrl_a_umlaut);
		assert_eq!(display_chord_with(&KeyChord::new(";").shift(), german), "Shift+Ö");
		assert_eq!(display_chord_with(&KeyChord::new("'"), german), "Ä");
		// On French AZERTY, M at the US `;` position matches directly rather than as `;`.
		assert_eq!(key_name_with(";", |_| Some('M')), ";");
		assert_eq!(key_name_with("`", |_| Some('0')), "`");
		assert_eq!(key_name_with("'", |_| None), "'");
		assert_eq!(key_name_with("'", |_| Some('\n')), "'");
		assert_eq!(key_name_with("'", |_| Some(' ')), "'");
		assert_eq!(key_name_with("K", |_| Some('Л')), "K");
		assert_eq!(key_name_with("F5", |_| Some('Л')), "F5");
	}

	#[cfg(windows)]
	#[test]
	fn windows_layouts_show_the_key_that_triggers_each_punctuation_shortcut() {
		use windows::{
			Win32::UI::Input::KeyboardAndMouse::{
				GetKeyboardLayout, HKL, KLF_NOTELLSHELL, LoadKeyboardLayoutW, UnloadKeyboardLayout,
			},
			core::PCWSTR,
		};
		let orig = unsafe { GetKeyboardLayout(0) };
		let with_layout = |klid: &str, check: &dyn Fn(HKL)| {
			let wide: Vec<u16> = klid.encode_utf16().chain(std::iter::once(0)).collect();
			let hkl = unsafe { LoadKeyboardLayoutW(PCWSTR(wide.as_ptr()), KLF_NOTELLSHELL) }.unwrap();
			check(hkl);
			if hkl != orig {
				let _ = unsafe { UnloadKeyboardLayout(hkl) };
			}
		};
		with_layout("00000409", &|hkl| {
			assert_eq!(key_name_with("'", |ch| layout_char_for_hkl(ch, hkl)), "'");
			assert_eq!(key_name_with(";", |ch| layout_char_for_hkl(ch, hkl)), ";");
		});
		with_layout("00000407", &|hkl| {
			assert_eq!(key_name_with("'", |ch| layout_char_for_hkl(ch, hkl)), "Ä");
			assert_eq!(key_name_with(";", |ch| layout_char_for_hkl(ch, hkl)), "Ö");
			assert_eq!(key_name_with("[", |ch| layout_char_for_hkl(ch, hkl)), "Ü");
			assert_eq!(key_name_with("]", |ch| layout_char_for_hkl(ch, hkl)), "+");
			assert_eq!(key_name_with("\\", |ch| layout_char_for_hkl(ch, hkl)), "#");
			assert_eq!(key_name_with("/", |ch| layout_char_for_hkl(ch, hkl)), "-");
			assert_eq!(key_name_with(",", |ch| layout_char_for_hkl(ch, hkl)), ",");
			assert_eq!(key_name_with(".", |ch| layout_char_for_hkl(ch, hkl)), ".");
			assert_eq!(key_name_with("-", |ch| layout_char_for_hkl(ch, hkl)), "-");
			assert_eq!(key_name_with("=", |ch| layout_char_for_hkl(ch, hkl)), "´");
		});
		with_layout("0000040E", &|hkl| {
			assert_eq!(key_name_with(";", |ch| layout_char_for_hkl(ch, hkl)), "É");
			assert_eq!(key_name_with("'", |ch| layout_char_for_hkl(ch, hkl)), "Á");
			assert_eq!(key_name_with("`", |ch| layout_char_for_hkl(ch, hkl)), "`");
		});
		with_layout("0000040C", &|hkl| {
			assert_eq!(key_name_with(";", |ch| layout_char_for_hkl(ch, hkl)), ";");
			assert_eq!(key_name_with(",", |ch| layout_char_for_hkl(ch, hkl)), ",");
			assert_eq!(key_name_with(".", |ch| layout_char_for_hkl(ch, hkl)), ":");
			assert_eq!(key_name_with("'", |ch| layout_char_for_hkl(ch, hkl)), "Ù");
		});
		with_layout("0000040B", &|hkl| {
			assert_eq!(key_name_with("'", |ch| layout_char_for_hkl(ch, hkl)), "'");
			assert_eq!(key_name_with(";", |ch| layout_char_for_hkl(ch, hkl)), "Ö");
		});
		with_layout("00000419", &|hkl| {
			assert_eq!(key_name_with(".", |ch| layout_char_for_hkl(ch, hkl)), ".");
			assert_eq!(key_name_with(";", |ch| layout_char_for_hkl(ch, hkl)), "Ж");
			assert_eq!(key_name_with("'", |ch| layout_char_for_hkl(ch, hkl)), "Э");
			assert_eq!(key_name_with(",", |ch| layout_char_for_hkl(ch, hkl)), "Б");
		});
	}
}
