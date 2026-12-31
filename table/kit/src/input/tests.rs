use super::*;

const ROW: Rect = Rect {
	left: 0.0,
	top: 0.0,
	right: 50.0,
	bottom: 10.0,
};

/// A frame of an open list of ten choices of which four fit: the first one drawn.
fn list_frame(input: &Input<u32>) -> usize {
	input.begin();
	let first = Host::choices(input, 10, 4);
	for row in first..first + 4 {
		Host::add(input, ROW, Some(100 + row as u32), Kind::Button, true);
	}
	first
}

#[test]
fn a_long_list_of_choices_follows_the_keys_and_the_wheel() {
	let at = Point::new(5.0, 5.0);
	let mut input = Input::<u32>::default();
	input.open_menu(0, at);
	assert_eq!(list_frame(&input), 0);
	// The sixth row is past what fits: the list moves to keep it in view, and Return
	// takes it, not the row drawn in its place.
	for _ in 0..6 {
		assert_eq!(input.key(Key::Down), Act::Used);
	}
	assert_eq!(list_frame(&input), 2);
	assert_eq!(input.key(Key::Confirm), Act::Click(105));
	assert!(!input.menu_open());
	// The wheel goes two rows a notch, and stops at the list's ends.
	input.open_menu(0, at);
	assert_eq!(list_frame(&input), 0);
	assert!(input.wheel(at, -1.0));
	assert_eq!(list_frame(&input), 2);
	input.wheel(at, -9.0);
	assert_eq!(list_frame(&input), 6);
	input.wheel(at, 20.0);
	assert_eq!(list_frame(&input), 0);
}

#[test]
fn a_key_presses_what_is_drawn_and_tab_shows_what_is_out_of_view() {
	let mut input = Input::<u32>::default();
	input.begin();
	Host::add(&input, ROW, Some(1), Kind::Button, true);
	input.set_focus(1, Kind::Button);
	assert_eq!(input.key(Key::Confirm), Act::Click(1));
	// Under a dialog, and on a page that no longer draws it, the button is not pressed.
	input.begin();
	Host::add(&input, ROW, Some(1), Kind::Button, true);
	Host::modal(&input);
	Host::add(&input, ROW, Some(2), Kind::Button, true);
	assert_eq!(input.key(Key::Confirm), Act::None);
	input.begin();
	assert_eq!(input.key(Key::Confirm), Act::None);
	// A field below what a scroll area shows: Tab comes to it and the area moves.
	input.blur();
	input.begin();
	Host::scroll(&input, &9, &mut |scroll| {
		scroll.set_extent(Rect::from_xywh(0.0, 0.0, 100.0, 100.0), 1000.0);
		Host::add(&input, ROW, Some(1), Kind::Field, true);
		Host::add_hidden(&input, 2, Kind::Field, true, 600.0, 640.0);
	});
	assert_eq!(input.at(Point::new(0.0, 0.0)), Some(1));
	input.key(Key::Tab { back: false });
	assert_eq!(input.focus(), Some(&1));
	assert!(!input.scroll_of(&9).animating());
	input.key(Key::Tab { back: false });
	assert_eq!(input.focus(), Some(&2));
	assert!(input.scroll_of(&9).animating());
}

/// One frame: a field, a button, and a dialog over them with its two buttons.
fn dialog_frame(input: &Input<u32>, dialog: bool) {
	input.begin();
	Host::add(
		input,
		Rect::from_xywh(0.0, 0.0, 200.0, 30.0),
		Some(1),
		Kind::Field,
		true,
	);
	Host::add(
		input,
		Rect::from_xywh(0.0, 40.0, 200.0, 30.0),
		Some(2),
		Kind::Button,
		true,
	);
	Host::keys(input, Some(2), None);
	if dialog {
		Host::modal(input);
		Host::keys(input, Some(10), Some(11));
		Host::add(
			input,
			Rect::from_xywh(0.0, 100.0, 90.0, 30.0),
			Some(10),
			Kind::Button,
			true,
		);
		Host::add(
			input,
			Rect::from_xywh(100.0, 100.0, 90.0, 30.0),
			Some(11),
			Kind::Button,
			true,
		);
	}
}

#[test]
fn a_dialog_answers_return_and_escape() {
	let mut input: Input<u32> = Input::default();
	dialog_frame(&input, false);
	assert!(matches!(input.key(Key::Confirm), Act::Click(2)));
	assert!(
		matches!(input.key(Key::Escape), Act::None),
		"no way out named"
	);
	dialog_frame(&input, true);
	assert!(matches!(input.key(Key::Confirm), Act::Click(10)));
	assert!(matches!(input.key(Key::Escape), Act::Click(11)));
	// The key goes to what has the keyboard first.
	input.key(Key::Tab { back: false });
	input.key(Key::Tab { back: false });
	assert!(matches!(input.key(Key::Confirm), Act::Click(11)));
}

/// A field under a dialog is not typed in, and has the keyboard again once the dialog is gone.
#[test]
fn a_field_under_a_dialog_takes_no_text() {
	let mut input: Input<u32> = Input::default();
	input.set_focus(1, Kind::Field);
	assert!(input.wants_text(), "before its first drawing too");
	dialog_frame(&input, false);
	assert!(input.wants_text());
	dialog_frame(&input, true);
	let mut text = String::from("Name");
	assert!(!input.wants_text() && !input.typed(&mut text, "x"));
	assert_eq!(text, "Name");
	assert_eq!(input.key(Key::Confirm), Act::Click(10));
	dialog_frame(&input, false);
	assert!(input.wants_text() && input.typed(&mut text, "x"));
	// The dialog's own field is typed in.
	dialog_frame(&input, true);
	Host::add(&input, ROW, Some(12), Kind::Field, true);
	input.set_focus(12, Kind::Field);
	assert!(input.wants_text());
}

#[test]
fn a_ring_shows_for_the_keyboard_and_a_long_press_is_no_click() {
	let mut input: Input<u32> = Input::default();
	dialog_frame(&input, false);
	let button = Point::new(50.0, 55.0);
	input.set_focus(2, Kind::Button);
	assert!(!Host::focused(&input, &2), "no ring without a key");
	input.blur();
	input.key(Key::Tab { back: false });
	input.key(Key::Tab { back: false });
	assert!(Host::focused(&input, &2), "Tab came to it");
	input.press(button);
	assert!(!Host::focused(&input, &2));
	assert_eq!(input.release(button), Some(2), "a short press clicks");
	// A screen that takes no long press: held as long, it still clicks.
	input.press(button);
	input.press_at = input.press_at.map(|(at, since)| (at, since - LONG_PRESS));
	input.tick();
	assert_eq!(input.release(button), Some(2));
	// Held still for long: taken once, and its release clicks nothing.
	input.long_press = true;
	input.press(button);
	assert!(!input.tick() || input.take_long().is_none());
	input.press_at = input.press_at.map(|(at, since)| (at, since - LONG_PRESS));
	assert!(input.tick());
	assert_eq!(input.take_long(), Some(2));
	assert_eq!(input.take_long(), None);
	assert_eq!(input.release(button), None);
	// A press that wandered is a drag, not a long press.
	input.press(button);
	input.moved(Point::new(90.0, 55.0));
	input.press_at = input.press_at.map(|(at, since)| (at, since - LONG_PRESS));
	input.tick();
	assert_eq!(input.take_long(), None);
}

/// One frame: a button in a scroll area that shows a tenth of its content.
fn scroll_frame(input: &Input<u32>) {
	input.begin();
	Host::scroll(input, &9, &mut |scroll| {
		scroll.set_extent(Rect::from_xywh(0.0, 0.0, 100.0, 100.0), 1000.0);
		Host::add(input, ROW, Some(1), Kind::Button, true);
	});
}

#[test]
fn a_long_press_lets_go_of_the_list_and_a_drag_is_not_one() {
	let mut input: Input<u32> = Input {
		long_press: true,
		..Input::default()
	};
	scroll_frame(&input);
	let at = Point::new(5.0, 5.0);
	input.press(at);
	input.press_at = input.press_at.map(|(at, since)| (at, since - LONG_PRESS));
	assert!(input.tick());
	assert_eq!(input.take_long(), Some(1));
	assert_eq!(input.release(at), None);
	input.moved(Point::new(5.0, 80.0));
	assert!(!input.scroll_of(&9).dragging(), "no button is down");
	// The list dragged a little, then held still: not a long press.
	let near = Point::new(5.0, 13.0);
	input.press(at);
	input.moved(near);
	assert!(input.scroll_of(&9).dragging());
	input.press_at = input.press_at.map(|(at, since)| (at, since - LONG_PRESS));
	input.tick();
	assert_eq!(input.take_long(), None);
	assert_eq!(input.release(near), None);
}

#[test]
fn a_dialog_over_what_has_the_keyboard_takes_its_keys() {
	let mut input: Input<u32> = Input::default();
	dialog_frame(&input, false);
	input.key(Key::Tab { back: false });
	input.key(Key::Tab { back: false });
	assert!(Host::focused(&input, &2));
	assert_eq!(input.key(Key::Confirm), Act::Click(2));
	// The dialog that click opened: Return and Escape are its own, at once.
	dialog_frame(&input, true);
	assert_eq!(input.key(Key::Confirm), Act::Click(10));
	assert_eq!(input.key(Key::Escape), Act::Click(11));
	assert_eq!(input.focus(), Some(&2));
	// The page that names its keys after drawing the dialog does not take them back.
	Host::keys(&input, Some(2), None);
	assert_eq!(input.key(Key::Confirm), Act::Click(10));
	// A ring is for the key that brought the keyboard: not for what is given it after.
	input.blur();
	input.set_focus(10, Kind::Button);
	assert!(!Host::focused(&input, &10));
}

#[test]
fn tab_goes_on_when_the_focused_row_is_under_a_dialog() {
	let mut input = Input::<u32>::default();
	input.begin();
	Host::add(&input, ROW, Some(1), Kind::Row, true);
	input.set_focus(1, Kind::Row);
	Host::modal(&input);
	Host::add(&input, ROW, Some(5), Kind::Row, true);
	Host::add(&input, ROW, Some(6), Kind::Row, true);
	assert_eq!(input.key(Key::Tab { back: false }), Act::Used);
	assert_eq!(input.focus(), Some(&5));
}

#[test]
fn an_open_list_closes_with_its_opener_and_keeps_the_keys() {
	let at = Point::new(5.0, 5.0);
	let mut input = Input::<u32>::default();
	input.begin();
	Host::add(&input, ROW, Some(1), Kind::Button, true);
	input.set_focus(1, Kind::Button);
	input.open_menu(0, at);
	// No row chosen: Return is not the button's under the list, nor a letter the screen's.
	assert_eq!(input.key(Key::Confirm), Act::Used);
	assert_eq!(input.key(Key::Letter('m')), Act::Used);
	assert_eq!(input.key(Key::Left), Act::Used);
	list_frame(&input);
	list_frame(&input);
	assert!(input.menu_open());
	// A frame that does not draw it: the next one starts without it.
	input.begin();
	assert!(input.menu_open());
	input.begin();
	assert!(!input.menu_open());
	assert!(!input.wheel(at, -1.0));
}

#[test]
fn a_dialog_covers_what_the_pointer_rests_on() {
	let mut input: Input<u32> = Input::default();
	dialog_frame(&input, false);
	input.moved(Point::new(50.0, 55.0));
	assert!(Host::state(&input, &2).hover);
	// A key opened the dialog: the pointer did not move.
	dialog_frame(&input, true);
	assert!(!Host::state(&input, &2).hover);
	assert_eq!(input.hover(), None);
	assert!(input.tick(), "a frame shows it unlit");
	dialog_frame(&input, false);
	assert!(input.tick(), "and one lit again");
	assert!(Host::state(&input, &2).hover);
}

#[test]
fn undo_does_not_bring_back_a_text_the_screen_replaced() {
	let mut input: Input<u32> = Input::default();
	dialog_frame(&input, false);
	input.set_focus(1, Kind::Field);
	let mut text = String::new();
	assert!(input.typed(&mut text, "hello"));
	// The line was sent: the field is empty and keeps the keyboard.
	text.clear();
	assert!(!input.edit_key(&mut text, EditKey::Undo, false));
	assert_eq!(text, "");
	assert!(input.typed(&mut text, "again"));
	assert!(input.edit_key(&mut text, EditKey::Undo, false));
	assert_eq!(text, "");
}

#[test]
fn a_field_keeps_to_its_rule() {
	let mut input: Input<u32> = Input::default();
	dialog_frame(&input, false);
	input.set_focus(1, Kind::Field);
	let mut text = String::new();
	assert!(input.typed_within(&mut text, "ab-12 cd9", Rule::code(6)));
	assert_eq!(text, "ab12cd");
	assert!(
		!input.typed_within(&mut text, "x", Rule::code(6)),
		"it is full"
	);
	assert!(!input.typed_within(&mut text, "--", Rule::digits(9)));
	// What is selected makes room.
	input.edit_key(&mut text, EditKey::SelectAll, false);
	assert!(input.typed_within(&mut text, "1234567", Rule::digits(4)));
	assert_eq!(text, "1234");
	// A length alone keeps every letter.
	input.edit_key(&mut text, EditKey::SelectAll, false);
	assert!(input.typed_within(&mut text, "a b-c, d!", Rule::up_to(5)));
	assert_eq!(text, "a b-c");
}

#[test]
fn what_is_only_pointed_at_takes_no_click_and_a_track_is_held() {
	let mut input = Input::<u32>::default();
	input.begin();
	Host::add(&input, ROW, Some(1), Kind::Block, true);
	let track = Rect::from_xywh(0.0, 20.0, 50.0, 10.0);
	Host::add(&input, track, Some(2), Kind::Slider, true);
	Host::track(&input, &2, track);
	let line = Point::new(5.0, 5.0);
	input.moved(line);
	assert_eq!(input.hover(), Some(&1), "it is found under the pointer");
	input.press(line);
	assert_eq!(input.release(line), None);
	assert_eq!(input.key(Key::Tab { back: false }), Act::Used);
	assert_eq!(input.focus(), Some(&2), "Tab does not come to it");
	// A press on the track holds it: the pointer's place along it is its value, on it or off.
	input.press(Point::new(25.0, 25.0));
	assert_eq!(input.sliding(), Some((2, 0.5)));
	input.moved(Point::new(80.0, 90.0));
	assert_eq!(input.sliding(), Some((2, 1.0)));
	assert_eq!(input.release(Point::new(80.0, 90.0)), None);
	assert_eq!(input.sliding(), None);
}
