//! Tasks: an app written with Bek UI's widgets, as Flutter's are. Its
//! state is a list of tasks, what is being typed and which tasks are
//! shown; its view is made from it; each message changes it.

use bek_sdk::ui::{
    App, FieldKind, ListTile, Node, Tint, Weight, button, caption, chip, chips, column, dialog,
    empty, field, page, section, snackbar, switch, title,
};

/// A task: what to do, and whether it is done.
struct Task {
    words: String,
    done: bool,
}

/// Which tasks are shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Show {
    All,
    Left,
    Done,
}

/// The app's state.
struct Tasks {
    tasks: Vec<Task>,
    typed: String,
    show: Show,
    /// Whether the dialog asking to clear the done ones is up.
    asking: bool,
    /// What the snackbar says, while it shows.
    said: Option<String>,
}

impl Default for Tasks {
    fn default() -> Self {
        let task = |words: &str, done| Task { words: words.to_owned(), done };
        Self {
            tasks: vec![task("Buy bread", false), task("Call Aziza", true), task("Read a chapter", false)],
            typed: String::new(),
            show: Show::All,
            asking: false,
            said: None,
        }
    }
}

/// What a person's acts say to the app.
#[derive(Clone)]
enum Msg {
    Typed(String),
    Add,
    Toggle(usize, bool),
    Show(Show),
    AskToClear,
    Clear,
    KeepAll,
    Dismiss,
}

impl App for Tasks {
    type Msg = Msg;

    fn view(&self) -> Node<Msg> {
        let left = self.tasks.iter().filter(|task| !task.done).count();
        page([
            title("Tasks"),
            self.adding(),
            self.filters(),
            caption(format!("{left} left")),
            self.list(),
            button("Clear the done ones", Weight::Tonal, Msg::AskToClear),
        ])
        .child_if(self.asking.then(|| self.asking_dialog()))
        .child_if(self.said.as_ref().map(|said| snackbar(said.clone(), Some(("OK", Msg::Dismiss)))))
    }

    fn update(&mut self, message: Msg) {
        match message {
            Msg::Typed(text) => self.typed = text,
            Msg::Add => self.add(),
            Msg::Toggle(index, done) => {
                if let Some(task) = self.tasks.get_mut(index) {
                    task.done = done;
                }
            }
            Msg::Show(show) => self.show = show,
            Msg::AskToClear => self.asking = true,
            Msg::Clear => self.clear(),
            Msg::KeepAll => self.asking = false,
            Msg::Dismiss => self.said = None,
        }
    }

    /// Back shuts the dialog or the snackbar first.
    fn back(&self) -> Option<Msg> {
        if self.asking {
            Some(Msg::KeepAll)
        } else {
            self.said.as_ref().map(|_| Msg::Dismiss)
        }
    }
}

impl Tasks {
    fn adding(&self) -> Node<Msg> {
        column([
            field("New task", (&self.typed, "What is there to do?"), FieldKind::Text, Msg::Typed),
            button("Add", Weight::Filled, Msg::Add),
        ])
    }

    fn filters(&self) -> Node<Msg> {
        let filter = |words: &str, show| chip(words, self.show == show, Msg::Show(show));
        chips([filter("All", Show::All), filter("Left", Show::Left), filter("Done", Show::Done)])
    }

    fn list(&self) -> Node<Msg> {
        let shown: Vec<Node<Msg>> = self
            .tasks
            .iter()
            .enumerate()
            .filter(|(_, task)| match self.show {
                Show::All => true,
                Show::Left => !task.done,
                Show::Done => task.done,
            })
            .map(|(index, task)| {
                let (icon, tint) = if task.done { ("check", Tint::Green) } else { ("schedule", Tint::Orange) };
                let toggle = switch(task.done, move |done| Msg::Toggle(index, done));
                ListTile::new(task.words.clone()).icon(icon, tint).trailing(toggle).into()
            })
            .collect();
        if shown.is_empty() {
            section([empty("check", "Nothing here", "Add a task, or show the others.")])
        } else {
            section(shown)
        }
    }

    fn asking_dialog(&self) -> Node<Msg> {
        let done = self.tasks.iter().filter(|task| task.done).count();
        dialog(
            "Clear the done tasks?",
            format!("{done} done task(s) go from the list."),
            [button("Keep", Weight::Text, Msg::KeepAll), button("Clear", Weight::Filled, Msg::Clear)],
        )
    }

    fn add(&mut self) {
        let words = self.typed.trim().to_owned();
        if !words.is_empty() {
            self.tasks.push(Task { words, done: false });
            self.typed.clear();
        }
    }

    fn clear(&mut self) {
        let before = self.tasks.len();
        self.tasks.retain(|task| !task.done);
        self.asking = false;
        self.said = Some(format!("{} task(s) cleared", before - self.tasks.len()));
    }
}

bek_sdk::run!(Tasks);
