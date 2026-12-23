//! What is read of a page, as Bek UI makes it.

use render::{Canvas, Fonts, Rect};

use super::*;
use crate::{Images, Viewport, draw, tap};

fn viewport() -> Viewport {
    Viewport::new(Rect::new(0.0, 50.0, 360.0, 600.0), false)
}

/// `markup` laid out, with what each selector of `listen` finds listening
/// for a tap.
fn page(markup: &str, listen: &[&str]) -> Document {
    let mut document = Document::new();
    document.set_markup(ROOT, markup).unwrap().unwrap();
    for selector in listen {
        for id in document.query_all(ROOT, selector) {
            document.listen(id, "click").unwrap();
        }
    }
    lay_out(&mut document);
    document
}

fn lay_out(document: &mut Document) {
    let canvas = &mut Canvas::new(360, 650);
    draw(document, viewport(), canvas, &mut Fonts::new(), &Images::default());
}

/// The things of the page, each its role and its name.
fn read(document: &Document) -> Vec<(Role, String)> {
    things(document).into_iter().map(|thing| (thing.role, thing.name)).collect()
}

fn is(role: Role, name: &str) -> (Role, String) {
    (role, name.to_owned())
}

const LIST: &str = "<x-page><x-app-bar><x-icon class='back'>chevron_left</x-icon><span>Sound</span>\
    </x-app-bar><x-caption>Volume</x-caption><x-section>\
    <x-row id='wifi'><x-tile><x-icon>wifi</x-icon></x-tile>\
      <x-text><b>Wi-Fi</b><small>Home</small></x-text><x-icon>chevron_right</x-icon></x-row>\
    <x-row><x-text><b>Vibrate</b></x-text><input type='checkbox' switch checked></x-row>\
    <x-row><x-text><b>Media</b><input type='range' min='50' max='250' value='100'>\
      <x-ends><small>Low</small><small>High</small></x-ends></x-text></x-row>\
    <x-row><b>Model</b><x-value>X3</x-value></x-row>\
    <x-row id='hidden' style='display: none'><b>Gone</b></x-row></x-section>\
    <p>A <a href='https://bek.uz'>link</a> in a text.</p></x-page>";

#[test]
fn a_page_is_read_as_a_person_goes_down_it() {
    let document = page(LIST, &[".back", "#wifi"]);
    let expected = [
        is(Role::Button, ""),
        is(Role::Heading, "Sound"),
        is(Role::Heading, "Volume"),
        is(Role::Button, "Wi-Fi, Home"),
        is(Role::Switch, "Vibrate"),
        is(Role::Slider, "Media"),
        is(Role::Text, "Model, X3"),
        is(Role::Text, "A link in a text."),
        is(Role::Link, "link"),
    ];
    assert_eq!(read(&document), expected);
    let things = things(&document);
    assert_eq!(things[0].icon.as_deref(), Some("chevron_left"), "called as its icon is");
    assert_eq!((things[4].on, things[5].value.as_deref()), (Some(true), Some("25%")));
}

#[test]
fn a_link_is_found_in_its_text() {
    let mut document = page(LIST, &[]);
    let all = things(&document);
    let link = all.iter().position(|thing| thing.role == Role::Link).unwrap();
    let at = spot(&mut document, viewport(), &mut Fonts::new(), &all, link).unwrap();
    assert!(tap(&mut document, viewport(), &mut Fonts::new(), at));
    assert_eq!(document.take_pending_open().as_deref(), Some("https://bek.uz"));
}

#[test]
fn a_field_is_called_by_its_label_or_what_it_asks_for_and_a_password_is_not_told() {
    let markup = "<x-field><label>Name</label><input value='Ali'></x-field>\
        <x-search><x-icon>search</x-icon><input placeholder='Search'>\
          <x-icon id='clear'>close</x-icon></x-search>\
        <x-field><label>Password</label><input type='password' value='secret'></x-field>\
        <x-row><b>Off</b><input type='checkbox' disabled></x-row>";
    let document = page(markup, &["#clear"]);
    let things = things(&document);
    let expected = [
        is(Role::Field, "Name"),
        is(Role::Field, "Search"),
        is(Role::Button, ""),
        is(Role::Field, "Password"),
        is(Role::Switch, "Off"),
    ];
    assert_eq!(read(&document), expected);
    assert_eq!(things[0].value.as_deref(), Some("Ali"));
    assert!(things[3].secret && things[3].value.is_none());
    assert!(things[4].disabled && things[4].on == Some(false) && !things[3].disabled);
}

#[test]
fn what_has_things_of_its_own_in_it_is_read_without_them() {
    let markup = "<x-row id='alarm'><x-text><b>07:00</b><small>Mon</small></x-text>\
          <x-switch id='switch' role='switch' aria-checked='true' aria-label='Alarm'></x-switch>\
        </x-row>\
        <x-tabs><x-tab>One</x-tab><x-tab class='selected'>Two</x-tab></x-tabs>\
        <div id='photo' aria-label='Photo of June 3'><img></div>\
        <div id='list'><x-row><b>A</b></x-row><x-row><b>B</b></x-row></div>\
        <x-icon aria-hidden='true'>add</x-icon>";
    let document = page(markup, &["#alarm", "#switch", "x-tab", "#photo", "#list"]);
    let expected = [
        is(Role::Button, "07:00, Mon"),
        is(Role::Switch, "Alarm"),
        is(Role::Tab, "One"),
        is(Role::Tab, "Two"),
        is(Role::Button, "Photo of June 3"),
        is(Role::Text, "A"),
        is(Role::Text, "B"),
    ];
    assert_eq!(read(&document), expected);
    let things = things(&document);
    assert_eq!(things[1].on, Some(true));
    assert!(things[3].chosen && !things[2].chosen);
}

#[test]
fn under_a_dialog_nothing_is_read() {
    let markup = "<x-page><x-row><b>Row</b></x-row></x-page>\
        <x-dialog><x-card><h2>Delete?</h2><p>It is gone for good.</p>\
        <x-actions><button>Cancel</button><button>Delete</button></x-actions></x-card></x-dialog>";
    let mut document = page(markup, &["x-dialog"]);
    let all = things(&document);
    let expected = [
        is(Role::Heading, "Delete?"),
        is(Role::Text, "It is gone for good."),
        is(Role::Button, "Cancel"),
        is(Role::Button, "Delete"),
    ];
    assert_eq!(read(&document), expected);
    let fonts = &mut Fonts::new();
    for (index, thing) in all.iter().enumerate() {
        let shown = visible(&document, viewport(), thing).expect("all of it shows");
        let middle = (shown.center_x(), shown.center_y());
        let found = thing_at(&mut document, viewport(), fonts, &all, middle);
        assert_eq!(found, Some(index), "{thing:?}");
    }
}

#[test]
fn a_tap_on_a_things_spot_is_its_own_whatever_else_is_in_it() {
    // The inner button is in the middle of the row.
    let markup = "<div id='row'><b>Song</b><button>Play</button></div>";
    let mut document = page(markup, &["#row"]);
    let sheet = "body { margin: 0; } #row { display: flex; align-items: center; height: 60px; } \
                 b { width: 150px; } button { width: 60px; height: 60px; }";
    document.add_stylesheet(sheet).unwrap();
    lay_out(&mut document);
    let all = things(&document);
    assert_eq!(read(&document), [is(Role::Button, "Song"), is(Role::Button, "Play")]);
    let fonts = &mut Fonts::new();
    let row = spot(&mut document, viewport(), fonts, &all, 0).unwrap();
    let play = spot(&mut document, viewport(), fonts, &all, 1).unwrap();
    assert!(play.0 > 150.0 && row.0 < 150.0, "{row:?}, {play:?}");
    document.take_events();
    assert!(tap(&mut document, viewport(), fonts, row));
    let taken = document.take_events();
    assert!(taken.iter().all(|event| event.target != all[1].node), "{taken:?}");
}

#[test]
fn a_thing_out_of_sight_is_brought_where_it_shows() {
    let rows = "<x-row><b>Row</b></x-row>".repeat(40);
    let mut document = page(&format!("<x-page><x-section>{rows}</x-section></x-page>"), &["x-row"]);
    let all = things(&document);
    assert_eq!(all.len(), 40);
    assert!(visible(&document, viewport(), &all[30]).is_none());
    assert!(!bring(&mut document, viewport(), &all[2]), "it shows");
    assert!(bring(&mut document, viewport(), &all[30]));
    lay_out(&mut document);
    let shown = visible(&document, viewport(), &all[30]).unwrap();
    assert!((shown.height - 58.0).abs() < 2.0, "all of it: {shown:?}");
    assert!(visible(&document, viewport(), &all[31]).is_some(), "and the next one");
    assert!(bring(&mut document, viewport(), &all[0]));
    lay_out(&mut document);
    assert!(visible(&document, viewport(), &all[0]).is_some());
}

#[test]
fn a_slider_goes_a_step_at_a_time_and_no_further_than_its_ends() {
    let mut document = page("<input type='range' min='0' max='100' value='98'>", &[]);
    let [slider] = <[Thing; 1]>::try_from(things(&document)).unwrap();
    document.listen(slider.node, "change").unwrap();
    document.take_events();
    assert!(nudge(&mut document, slider.node, true));
    assert_eq!(document.value(slider.node), "100");
    assert_eq!(document.take_events().len(), 1, "the page is told");
    assert!(!nudge(&mut document, slider.node, true));
    assert!(nudge(&mut document, slider.node, false));
    assert_eq!(document.value(slider.node), "95");
    assert!(!nudge(&mut document, ROOT, true));
}
