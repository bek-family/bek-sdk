// {{title}}: a Bek OS app in C. Its page is its ui/main.html, its look
// its ui/style.css, its words its translations (i18n/), in the phone's
// language; a tap on its button is counted.

#include <stdbool.h>
#include <stdint.h>
#include <string.h>

#include "phone_app.h"

// The page's caption and its button, how many taps there were, and the
// phone's language the page says its words in.
static bek_host_dom_node_t caption;
static bek_host_dom_node_t button;
static uint32_t taps;
static phone_app_string_t language;

// A string of the world's, borrowing `text`.
static phone_app_string_t text_of(const char *text) {
    phone_app_string_t string;
    phone_app_string_set(&string, text);
    return string;
}

// Whether `string` is `text`.
static bool is(const phone_app_string_t *string, const char *text) {
    return string->len == strlen(text) && memcmp(string->ptr, text, string->len) == 0;
}

// The first element under `scope` the selector matches.
static bek_host_dom_node_t first(bek_host_dom_node_t scope, const char *selector) {
    phone_app_string_t wanted = text_of(selector);
    bek_host_dom_list_node_t found;
    bek_host_dom_query_all(scope, &wanted, &found);
    bek_host_dom_node_t node = found.len > 0 ? found.ptr[0] : scope;
    bek_host_dom_list_node_free(&found);
    return node;
}

// The word `key` given `args`, set as `node`'s text.
static void say(bek_host_dom_node_t node, phone_app_string_t key,
                bek_phone_words_list_tuple2_string_arg_t *args) {
    phone_app_string_t word;
    bek_phone_words_word(&key, args, &word);
    bek_host_dom_set_text(node, &word);
    phone_app_string_free(&word);
}

// Every element under `scope` that names a word by data-t given it as
// its text.
static void translate(bek_host_dom_node_t scope) {
    phone_app_string_t selector = text_of("[data-t]");
    phone_app_string_t attribute = text_of("data-t");
    bek_host_dom_list_node_t found;
    bek_host_dom_query_all(scope, &selector, &found);
    for (size_t at = 0; at < found.len; at++) {
        phone_app_string_t key;
        if (bek_host_dom_get_attribute(found.ptr[at], &attribute, &key)) {
            bek_phone_words_list_tuple2_string_arg_t none = {NULL, 0};
            say(found.ptr[at], key, &none);
            phone_app_string_free(&key);
        }
    }
    bek_host_dom_list_node_free(&found);
}

// The caption says how many taps there were.
static void show_taps(void) {
    bek_phone_words_tuple2_string_arg_t count = {
        .f0 = text_of("count"),
        .f1 = {.tag = BEK_PHONE_WORDS_ARG_NUMBER, .val = {.number = taps}},
    };
    bek_phone_words_list_tuple2_string_arg_t args = {&count, 1};
    say(caption, text_of("app-taps"), &args);
}

// The page's words said again when the phone's language changed.
static void follow_language(bek_host_dom_node_t root) {
    phone_app_string_t now;
    bek_host_host_api_locale(&now);
    bool same = now.len == language.len && memcmp(now.ptr, language.ptr, now.len) == 0;
    if (same) {
        phone_app_string_free(&now);
        return;
    }
    phone_app_string_free(&language);
    language = now;
    translate(root);
    show_taps();
}

// The app's own file at `path` added as the page's look, or set as its
// markup.
static void own_file(const char *path, bool markup) {
    phone_app_string_t named = text_of(path);
    phone_app_string_t contents;
    if (!bek_phone_resources_get(&named, &contents)) {
        return;
    }
    phone_app_string_t failed;
    if (!markup) {
        bek_host_dom_add_stylesheet(&contents);
    } else if (!bek_host_dom_set_markup(bek_host_dom_root(), &contents, &failed)) {
        phone_app_string_free(&failed);
    }
    phone_app_string_free(&contents);
}

void exports_phone_app_init(void) {
    own_file("ui/style.css", false);
    own_file("ui/main.html", true);
    bek_host_dom_node_t root = bek_host_dom_root();
    caption = first(root, ".taps");
    button = first(root, ".tap");
    phone_app_string_t click = text_of("click");
    bek_host_dom_listen(button, &click);
    follow_language(root);
}

void exports_phone_app_update(void) {
    bek_host_dom_list_event_t events;
    bek_host_dom_events(&events);
    for (size_t at = 0; at < events.len; at++) {
        bek_host_dom_event_t *event = &events.ptr[at];
        if (is(&event->kind, "click") && event->current == button) {
            taps++;
            show_taps();
        }
    }
    bek_host_dom_list_event_free(&events);
    follow_language(bek_host_dom_root());
}
