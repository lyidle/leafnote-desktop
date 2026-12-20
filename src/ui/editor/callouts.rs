//! The menu changes only the key inside the existing [!TYPE] marker. Both
//! typing and choosing from the menu therefore use the normal undo stack.
use super::*;
use component::menu::{PopupMenu, PopupMenuItem};

#[derive(Clone)]
struct Target {
    range: Range<usize>,
    key: String,
    revision: u64,
    page: u64,
}
impl Editor {
    fn callout_at(&self, at: usize, cx: &App) -> Option<Target> {
        let n = self.doc.read(cx);
        let b = n.data.as_ref()?;
        let layer = b
            .outline
            .at(at)
            .layers()
            .iter()
            .rev()
            .find(|l| l.key.is_some())?;
        let range = b.outline.rows.get(layer.start?)?.callout_key(&b.text)?;
        Some(Target {
            key: b.text[range.clone()].to_owned(),
            range,
            revision: b.rev,
            page: n.slice.as_ref()?.start.byte,
        })
    }
    fn switch_callout(&mut self, target: &Target, key: &str, w: &mut Window, cx: &mut Cx) {
        // Another window may have edited or paged the same note while
        // this menu was open. Do not apply a stale byte offset.
        if !self.editable(cx) || self.doc.read(cx).composing.is_some() {
            return;
        }
        let Some(live) = self.callout_at(target.range.start, cx) else {
            return;
        };
        if live.page != target.page
            || live.revision != target.revision
            || live.range != target.range
            || live.key != target.key
            || live.key.eq_ignore_ascii_case(key)
        {
            return;
        }
        let value = if live.key.chars().any(|ch| ch.is_ascii_lowercase()) {
            key.to_ascii_lowercase()
        } else {
            key.to_ascii_uppercase()
        };
        let sel = Sel::point(live.range.start + value.len());
        self.focus.focus(w, cx);
        self.edit(live.range, &value, sel, false, w, cx);
    }
}

pub(super) fn menu(
    m: PopupMenu,
    editor: &WeakEntity<Editor>,
    w: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let pos = w.mouse_position();
    let Ok(Some((target, choices))) = editor.read_with(cx, |s, cx| {
        let byte = s.byte_at(pos)?;
        let target = s.callout_at(byte, cx)?;
        let profile = &s.session.read(cx).config.profiles[s.sticky as usize];
        let choices = profile
            .callouts
            .iter()
            .map(|c| (c.key.clone(), c.display_label().to_owned()))
            .collect::<Vec<_>>();
        Some((target, choices))
    }) else {
        return m;
    };
    if choices.is_empty() {
        return m;
    }
    let editor = editor.clone();
    m.submenu(tr("更改提示块类型"), w, cx, move |mut list, _, _| {
        list = list.scrollable(true).max_h(px(330.));
        for (key, name) in &choices {
            let key = key.clone();
            let editor = editor.clone();
            let target = target.clone();
            let title = format!("{name}   [!{}]", key.to_ascii_uppercase());
            list = list.item(
                PopupMenuItem::new(title)
                    .checked(target.key.eq_ignore_ascii_case(&key))
                    .on_click(move |_, w, cx| {
                        let _ = editor.update(cx, |s, cx| s.switch_callout(&target, &key, w, cx));
                    }),
            );
        }
        list
    })
    .separator()
}
