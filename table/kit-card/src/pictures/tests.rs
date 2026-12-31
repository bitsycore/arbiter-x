use super::line::{Job, Line};
use super::*;
use skia_safe::{Color, EncodedImageFormat, surfaces};

fn image(width: i32, height: i32, color: Color) -> Image {
	let mut surface = surfaces::raster_n32_premul((width, height)).unwrap();
	surface.canvas().clear(color);
	surface.image_snapshot()
}

/// A picture 400 by 560 of one color, as a file.
fn file(color: Color, format: EncodedImageFormat) -> Vec<u8> {
	let data = image(400, 560, color).encode(None, format, 90).unwrap();
	data.as_bytes().to_vec()
}

fn pictures(budget: usize) -> Pictures {
	Pictures::new(Options {
		budget,
		long: 560.0,
		other: None,
	})
}

/// A pack's answer: a red picture for any key but two.
fn find(key: &str) -> Found {
	match key {
		"none" => Found::None,
		"broken" => Found::Load(Box::new(|| Some(vec![1, 2, 3]))),
		_ => Found::Load(Box::new(|| Some(file(Color::RED, EncodedImageFormat::PNG)))),
	}
}

/// Draws `key` 100 by 140: whether it was there, and the color in the middle.
fn drawn(pictures: &Pictures, key: &str) -> (bool, Color) {
	let mut surface = surfaces::raster_n32_premul((100, 140)).unwrap();
	let rect = Rect::from_wh(100.0, 140.0);
	let came = pictures.draw(surface.canvas(), rect, key, || find(key));
	let image = surface.image_snapshot();
	(came, image.peek_pixels().unwrap().get_color((50, 70)))
}

fn until_polled(pictures: &Pictures) {
	let start = std::time::Instant::now();
	while !pictures.poll() {
		assert!(start.elapsed().as_secs() < 10, "the threads never answered");
		std::thread::sleep(Duration::from_millis(1));
	}
}

fn kept_eighths(pictures: &Pictures, key: &str) -> Option<u8> {
	pictures
		.store
		.borrow()
		.kept
		.get(key)
		.map(|kept| kept.eighths)
}

/// No frame decodes: the card is drawn without its picture, a thread decodes it, and the next
/// drawing has it.
#[test]
fn a_drawing_does_not_wait_for_a_picture() {
	let pictures = pictures(64 << 20);
	assert!(!drawn(&pictures, "a").0, "only asked for");
	let arrived = pictures.arrived();
	assert_eq!(pictures.waited(), 1);
	assert!(pictures.waiting());
	// Drawn again before it came: still nothing, and it is not asked for twice.
	let mut surface = surfaces::raster_n32_premul((100, 140)).unwrap();
	let again = pictures.draw(surface.canvas(), Rect::from_wh(100.0, 140.0), "a", || {
		panic!("it is on its way")
	});
	assert!(!again);
	assert_eq!(pictures.waited(), 2);
	until_polled(&pictures);
	assert!(!pictures.waiting());
	assert!(pictures.arrived() > arrived);
	assert_eq!(drawn(&pictures, "a"), (true, Color::RED));
	assert_eq!(pictures.waited(), 2);
}

#[test]
fn what_cannot_be_read_is_missing_and_looked_for_once() {
	let pictures = pictures(64 << 20);
	pictures.set_at_once(true);
	for key in ["none", "broken"] {
		assert!(!pictures.missing(key) && !pictures.known(key));
		assert!(!drawn(&pictures, key).0);
		assert!(pictures.missing(key) && pictures.known(key));
	}
	assert!(drawn(&pictures, "a").0);
	assert!(!pictures.missing("a") && pictures.known("a"));
	// One whose file came is looked for again.
	pictures.came("none");
	assert!(!pictures.known("none"));
}

/// One still to be fetched is waited for, and looked for again at each drawing.
#[test]
fn a_file_on_its_way_is_not_missing() {
	let pictures = pictures(64 << 20);
	let mut surface = surfaces::raster_n32_premul((100, 140)).unwrap();
	let rect = Rect::from_wh(100.0, 140.0);
	assert!(!pictures.draw(surface.canvas(), rect, "a", || Found::Awaited));
	assert_eq!(pictures.waited(), 1);
	assert!(!pictures.known("a") && !pictures.waiting());
	let arrived = pictures.arrived();
	pictures.came("a");
	assert!(pictures.arrived() > arrived);
}

#[test]
fn the_budget_lets_go_of_what_was_used_longest_ago() {
	let one = bytes_of(Some(&image(30, 30, Color::RED)));
	let mut store = Store::new(2 * one);
	store.insert("a", 8, Some(image(30, 30, Color::RED)));
	store.insert("b", 8, Some(image(30, 30, Color::RED)));
	assert!(store.get("a", 8).is_some());
	store.insert("c", 8, Some(image(30, 30, Color::RED)));
	let mut kept: Vec<&str> = store.kept.keys().map(String::as_str).collect();
	kept.sort_unstable();
	assert_eq!(kept, ["a", "c"]);
	assert_eq!(store.bytes, 2 * one);
	// A smaller budget is met as the next one comes.
	let pictures = pictures(64 << 20);
	pictures.set_at_once(true);
	for key in ["a", "b", "c"] {
		assert!(drawn(&pictures, key).0);
	}
	pictures.set_budget(1);
	assert!(drawn(&pictures, "d").0);
	assert_eq!(pictures.store.borrow().kept.len(), 1);
}

/// The size is the eighths of the file's a need reaches; a card on a table needs about half, an
/// upright card's width counting for its shape.
#[test]
fn a_picture_is_decoded_at_the_size_it_is_drawn() {
	assert_eq!(eighths(720.0, 720.0), 8);
	assert_eq!(eighths(2000.0, 720.0), 8);
	assert_eq!(eighths(1.0, 720.0), SMALLEST);
	assert_eq!(eighths(361.0, 720.0), 5);
	let all = Rect::from_wh(1.0, 1.0);
	assert_eq!(needed((100.0, 140.0), all, false), 140.0);
	assert_eq!(needed((140.0, 100.0), all, true), 140.0);
	// An 80-unit card that shows most of its picture, on a 2x screen: half its size.
	let most = Rect::from_ltrb(0.1, 0.1, 0.9, 0.9);
	assert_eq!(eighths(needed((160.0, 224.0), most, false), 720.0), 4);
	for format in [EncodedImageFormat::JPEG, EncodedImageFormat::PNG] {
		let half = decoded(&file(Color::BLUE, format), false, 4, None).unwrap();
		assert_eq!((half.width(), half.height()), (200, 280));
	}
}

/// A larger picture serves a smaller need, and takes the place of a smaller one, which is drawn
/// until then.
#[test]
fn a_larger_picture_takes_the_place_of_a_smaller_one() {
	let pictures = pictures(64 << 20);
	pictures.set_at_once(true);
	let mut surface = surfaces::raster_n32_premul((800, 800)).unwrap();
	let canvas = surface.canvas();
	let all = Rect::from_wh(1.0, 1.0);
	let wide = |width: f32| {
		let dest = Rect::from_wh(width, width * 1.4);
		let image = pictures.image(canvas, "a", dest, all, || find("a"));
		image.map(|image| image.width())
	};
	assert_eq!(wide(100.0), Some(100));
	assert_eq!(wide(300.0), Some(300));
	assert_eq!(wide(100.0), Some(300), "the larger serves");
	assert_eq!(pictures.store.borrow().kept.len(), 1);
	pictures.set_at_once(false);
	assert_eq!(wide(400.0), Some(300), "until the one wanted comes");
	until_polled(&pictures);
	assert_eq!(wide(400.0), Some(400));
}

/// A larger picture that can't be had leaves the smaller one, which serves until a file comes.
#[test]
fn a_larger_picture_that_cannot_be_had_leaves_the_smaller_one() {
	let pictures = pictures(64 << 20);
	pictures.set_at_once(true);
	let mut surface = surfaces::raster_n32_premul((800, 800)).unwrap();
	let canvas = surface.canvas();
	let all = Rect::from_wh(1.0, 1.0);
	let wide = |width: f32, found: &dyn Fn() -> Found| {
		let dest = Rect::from_wh(width, width * 1.4);
		let image = pictures.image(canvas, "a", dest, all, found);
		image.map(|image| image.width())
	};
	assert_eq!(wide(100.0, &|| find("a")), Some(100));
	assert_eq!(wide(400.0, &|| Found::None), Some(100));
	assert!(!pictures.missing("a"));
	let looked = || panic!("looked for once");
	assert_eq!(wide(400.0, &looked), Some(100));
	assert_eq!(wide(100.0, &looked), Some(100));
	// Its file came: looked for again.
	pictures.came("a");
	assert_eq!(wide(400.0, &|| find("a")), Some(400));
}

/// What a drawing shows now goes first, in its order; what earlier drawings asked for falls off
/// the end of the line; what was asked ahead to stay does, after the rest.
#[test]
fn the_line_puts_what_is_shown_first_and_drops_what_was_passed() {
	let job = |key: String, stays: bool| Job {
		generation: 0,
		key,
		file: File::Bytes(Arc::default()),
		sideways: false,
		eighths: 8,
		stays,
	};
	let mut line = Line::default();
	assert!(line.put(job("deck".into(), true), None).is_empty());
	// A first screen, then a second one drawn while the first still waits.
	for at in 0..line::AHEAD {
		let dropped = line.put(job(format!("first-{at}"), false), Some(at));
		assert!(dropped.is_empty());
	}
	let mut dropped = Vec::new();
	for at in 0..4 {
		dropped.extend(line.put(job(format!("second-{at}"), false), Some(at)));
	}
	let order: Vec<&str> = line.jobs.iter().map(|job| job.key.as_str()).collect();
	assert_eq!(
		order[..5],
		["second-0", "second-1", "second-2", "second-3", "first-0"]
	);
	assert_eq!(order.last(), Some(&"deck"));
	assert_eq!(order.len(), line::AHEAD + 1);
	let last = line::AHEAD - 1;
	let passed = [last, last - 1, last - 2, last - 3].map(|at| format!("first-{at}"));
	assert_eq!(dropped, passed);
}

/// A picture decoded ahead is there at its first drawing, at the size that drawing needs.
#[test]
fn pictures_are_decoded_ahead() {
	let pictures = pictures(64 << 20);
	let all = Rect::from_wh(1.0, 1.0);
	// Nothing drawn yet: as on a screen of two pixels a unit.
	pictures.prefetch(["a", "none"], (100.0, 140.0), all, true, find);
	until_polled(&pictures);
	assert!(!pictures.waiting());
	assert_eq!(kept_eighths(&pictures, "a"), Some(4));
	assert_eq!(drawn(&pictures, "a"), (true, Color::RED));
	assert_eq!(pictures.waited(), 0);
	assert!(!pictures.known("none"), "looked for when it is drawn");
}

/// A small picture is decoded off the frame even where the others are decoded in it.
#[test]
fn a_small_picture_never_holds_the_frame() {
	let pictures = pictures(64 << 20);
	pictures.set_at_once(true);
	assert!(!pictures.ready("a", SMALLEST, || find("a")));
	assert!(pictures.waiting());
	until_polled(&pictures);
	let mut surface = surfaces::raster_n32_premul((10, 10)).unwrap();
	let small = pictures.small(surface.canvas(), "a", SMALLEST, || find("a"));
	assert_eq!(small.map(|image| image.width()), Some(100));
}

/// What was let go of does not come back: the answers still on their way are dropped.
#[test]
fn forgetting_drops_what_is_on_its_way() {
	let pictures = pictures(64 << 20);
	assert!(!drawn(&pictures, "a").0);
	pictures.forget();
	assert!(!pictures.waiting());
	std::thread::sleep(Duration::from_millis(200));
	assert!(!pictures.poll());
	assert!(!pictures.known("a"));
	assert!(!drawn(&pictures, "a").0, "asked for again");
	until_polled(&pictures);
	assert!(drawn(&pictures, "a").0);
}

/// Files in memory decoded where they are drawn take a little of each frame: one that must wait
/// says so, and has its turn once the others' time has passed.
#[test]
fn fetched_pictures_wait_their_turn_to_be_decoded() {
	let pictures = pictures(64 << 20);
	pictures.set_at_once(true);
	let bytes = Arc::new(file(Color::RED, EncodedImageFormat::PNG));
	let mut surface = surfaces::raster_n32_premul((100, 140)).unwrap();
	let mut draw = || {
		let rect = Rect::from_wh(100.0, 140.0);
		pictures.draw(surface.canvas(), rect, "a", || Found::Bytes(bytes.clone()))
	};
	*pictures.paced.borrow_mut() = Paced {
		since: Instant::now(),
		spent: Duration::from_secs(1),
	};
	assert!(!pictures.poll());
	// The stretch may end while the test runs on a busy machine: then it is there at once.
	if !draw() {
		assert_eq!(pictures.waited(), 1);
		assert!(pictures.poll(), "worth drawing again");
	}
	std::thread::sleep(DECODE_WINDOW + Duration::from_millis(4));
	assert!(draw());
	assert!(pictures.paced.borrow().spent < Duration::from_secs(1));
}

/// A card printed landscape whose file holds it on its side is turned upright; one stored as it
/// is read stays.
#[test]
fn a_picture_on_its_side_is_turned() {
	let mut surface = surfaces::raster_n32_premul((40, 56)).unwrap();
	surface.canvas().clear(Color::RED);
	// Its left edge, once turned: the bottom of the file.
	let mut paint = Paint::default();
	paint.set_color(Color::BLUE);
	(surface.canvas()).draw_rect(Rect::from_ltrb(0.0, 46.0, 40.0, 56.0), &paint);
	let stored = surface.image_snapshot();
	let stored = stored.encode(None, EncodedImageFormat::PNG, None).unwrap();
	let turned = decoded(stored.as_bytes(), true, 8, None).unwrap();
	assert_eq!((turned.width(), turned.height()), (56, 40));
	let pixels = turned.peek_pixels().unwrap();
	assert_eq!(pixels.get_color((4, 20)), Color::BLUE);
	assert_eq!(pixels.get_color((40, 20)), Color::RED);
	let kept = decoded(stored.as_bytes(), false, 8, None).unwrap();
	assert_eq!((kept.width(), kept.height()), (40, 56));
}

/// A format Skia does not read here goes to the game's own reader; the others do not.
#[test]
fn another_format_is_read_by_the_game() {
	let other: Other = |bytes| {
		bytes
			.starts_with(b"mine")
			.then(|| image(80, 112, Color::GREEN))
	};
	let half = decoded(b"mine", false, 4, Some(other)).unwrap();
	assert_eq!((half.width(), half.height()), (40, 56));
	let png = file(Color::RED, EncodedImageFormat::PNG);
	assert_eq!(whole(&png, Some(other)).unwrap().width(), 400);
	assert!(whole(b"mine", None).is_none());
}

#[test]
fn pixels_make_a_picture_of_their_size_alone() {
	assert!(from_rgba((2, 1), vec![255; 8]).is_some());
	assert!(from_rgba((2, 2), vec![255; 8]).is_none());
	assert!(from_rgba((0, 0), Vec::new()).is_none());
	assert!(from_rgba((usize::MAX, 2), vec![255; 8]).is_none());
}

/// In a browser the page decodes, a few at a time; what it cannot decode is decoded here, and
/// what comes after everything was let go is dropped.
#[test]
fn the_page_decodes_a_few_at_a_time() {
	page_decodes();
	let pictures = pictures(64 << 20);
	let keys: Vec<String> = (0..=page::AHEAD).map(|at| format!("card-{at}")).collect();
	for key in &keys {
		assert!(!drawn(&pictures, key).0);
	}
	let jobs = pictures.jobs();
	assert_eq!(jobs.len(), page::AHEAD);
	assert!(pictures.jobs().is_empty(), "each once");
	assert!(pictures.poll(), "the last one waits for a later drawing");
	assert!(!drawn(&pictures, &keys[0]).0 && pictures.jobs().is_empty());
	// The page's pixels, at the file's size: brought to the size drawn.
	let green = [0, 255, 0, 255].repeat(400 * 560);
	assert!(pictures.decoded(jobs[0].0, (400, 560), Some(green)));
	assert_eq!(drawn(&pictures, &keys[0]), (true, Color::GREEN));
	assert_eq!(kept_eighths(&pictures, &keys[0]), Some(2));
	assert!(!pictures.decoded(jobs[0].0, (400, 560), None), "answered");
	// What it could not decode, or answers wrong, is decoded here.
	assert!(pictures.decoded(jobs[1].0, (0, 0), None));
	assert!(pictures.decoded(jobs[2].0, (400, 560), Some(vec![0; 16])));
	for key in &keys[1..3] {
		assert_eq!(drawn(&pictures, key), (true, Color::RED));
	}
	// There is room for the one that waited.
	assert!(!drawn(&pictures, &keys[page::AHEAD]).0);
	assert_eq!(pictures.jobs().len(), 1);
	pictures.forget();
	assert!(!pictures.decoded(jobs[3].0, (0, 0), None));
	assert!(!pictures.known(&keys[3]));
}
