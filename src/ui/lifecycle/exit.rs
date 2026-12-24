//! The main window and stickies share documents. Check them as a group
//! before closing any window, including when only stickies are running.
use super::*;
use decision::Answer;
use tabs::Closing;

struct Saving(Option<AnyWindowHandle>);
impl Global for Saving {}

pub(in crate::ui) fn report_owner(session: &Session, cx: &App) -> Option<AnyWindowHandle> {
    if let Some(saving) = cx.try_global::<Saving>() {
        return saving.0;
    }
    let active = cx.active_window();
    let mut windows = session
        .main
        .iter()
        .chain(session.stickies.iter())
        .map(|(_, w)| *w);
    windows
        .clone()
        .find(|w| Some(*w) == active)
        .or_else(|| windows.next())
}

pub(in crate::ui) fn manual(note: &Note, cx: &App) -> bool {
    note.error.is_some() || !note.can_auto_save(cx)
}

pub(in crate::ui) fn ask_notes(
    owner: Option<AnyWindowHandle>,
    notes: Vec<Entity<Note>>,
    cx: &mut App,
    done: impl FnOnce(Answer, Vec<Entity<Note>>, &mut App) + 'static,
) {
    let snapshot = |notes: &[Entity<Note>], cx: &App| {
        notes
            .iter()
            .map(|note| {
                let n = note.read(cx);
                (n.path.clone(), n.data.as_ref().map(|data| data.rev))
            })
            .collect::<Vec<_>>()
    };
    let before = snapshot(&notes, cx);
    let mut detail = tr("有笔记尚未保存。放弃更改会丢失未写入磁盘的内容。").to_owned();
    let mut names = std::collections::HashMap::new();
    for (path, _) in &before {
        *names
            .entry(path.file_name().unwrap_or_default())
            .or_insert(0) += 1;
    }
    for (path, _) in &before {
        let name = path.file_name().unwrap_or_default();
        let duplicate = names[name] > 1;
        detail.push_str("\n• ");
        detail.push_str(&if duplicate { path.as_os_str() } else { name }.to_string_lossy());
    }
    decision::Question {
        title: tr("保存更改？"),
        detail,
        accept: tr("保存后关闭"),
        alternative: Some(tr("放弃")),
    }
    .open(owner, cx, move |answer, cx| {
        // A file event or another editor may have changed the target.
        let answer = if snapshot(&notes, cx) == before {
            answer
        } else {
            Answer::Cancel
        };
        done(answer, notes, cx);
    });
}

type Rooms = Vec<(Entity<Room>, AnyWindowHandle)>;

fn rooms(book: &Entity<Session>, cx: &App) -> Rooms {
    let session = book.read(cx);
    session
        .stickies
        .iter()
        .chain(session.main.iter())
        .filter_map(|(room, window)| Some((room.upgrade()?, *window)))
        .collect()
}

fn pending(rooms: &Rooms, cx: &App) -> Vec<Entity<Note>> {
    let mut seen = std::collections::HashSet::new();
    rooms
        .iter()
        .flat_map(|(room, _)| room.read(cx).need_save(&Closing::Window, cx))
        .filter(|note| seen.insert(note.entity_id()))
        .collect()
}

fn ready(
    book: &Entity<Session>,
    rooms: &Rooms,
    owner: Option<AnyWindowHandle>,
    cx: &mut App,
) -> bool {
    let session = book.read(cx);
    if session.copying || session.deleting.is_some() {
        failure::show(owner, tr("正在处理文件，请稍后再关闭").into(), cx);
        return false;
    }
    for (room, window) in rooms {
        let r = room.read(cx);
        if r.dialog.is_some()
            || r.pending_close.is_some()
            || r.activity.is_some()
            || window
                .update(cx, |_, w, cx| w.has_active_dialog(cx))
                .unwrap_or(true)
        {
            failure::show(owner, tr("请先完成当前操作，再退出墨页。").into(), cx);
            return false;
        }
    }
    true
}

pub(in crate::ui) fn request(book: Entity<Session>, owner: Option<AnyWindowHandle>, cx: &mut App) {
    if decision::raise(cx) || cx.try_global::<Saving>().is_some() {
        return;
    }
    let targets = rooms(&book, cx);
    if !ready(&book, &targets, owner, cx) {
        return;
    }
    let notes = pending(&targets, cx);
    if notes.iter().any(|n| n.read(cx).composing.is_some()) {
        failure::show(owner, tr("请先结束输入法组字").into(), cx);
        return;
    }
    // Finish automatic writes first, so "discard" only applies to the
    // manual edits named in the question.
    let auto = notes
        .iter()
        .filter(|n| n.read(cx).saving || !manual(n.read(cx), cx))
        .cloned()
        .collect::<Vec<_>>();
    if !auto.is_empty() {
        save(book, owner, auto, cx);
    } else if notes.is_empty() {
        finish(targets, cx);
    } else {
        ask_notes(owner, notes, cx, move |answer, notes, cx| {
            if answer == Answer::Cancel {
                return;
            }
            let targets = rooms(&book, cx);
            if !ready(&book, &targets, owner, cx) || pending(&targets, cx) != notes {
                return;
            }
            match answer {
                Answer::Accept => save(book, owner, notes, cx),
                Answer::Alternative => finish(targets, cx),
                Answer::Cancel => {}
            }
        });
    }
}

fn save(
    book: Entity<Session>,
    owner: Option<AnyWindowHandle>,
    notes: Vec<Entity<Note>>,
    cx: &mut App,
) {
    if notes.iter().any(|n| n.read(cx).loading) {
        failure::show(owner, tr("请稍候，文件正在读写").into(), cx);
        return;
    }
    cx.set_global(Saving(owner));
    let (tx, rx) = async_channel::bounded(1);
    let listeners = notes
        .iter()
        .map(|doc| {
            let tx = tx.clone();
            let listener = cx.subscribe(doc, move |_, _: &Change, _| {
                let _ = tx.try_send(());
            });
            if !doc.read(cx).saving {
                doc.update(cx, |n, cx| n.save(cx));
            }
            listener
        })
        .collect::<Vec<_>>();
    let _ = tx.try_send(());
    cx.spawn(async move |cx| {
        while rx.recv().await.is_ok() {
            if cx.update(|cx| notes.iter().any(|n| n.read(cx).saving)) {
                continue;
            }
            drop(listeners);
            cx.update(|cx| {
                cx.remove_global::<Saving>();
                // A failed save has already reported the error.
                if notes
                    .iter()
                    .all(|n| !n.read(cx).dirty && n.read(cx).error.is_none())
                {
                    request(book, owner, cx);
                }
            });
            break;
        }
    })
    .detach();
}

fn finish(targets: Rooms, cx: &mut App) {
    for (room, window) in targets {
        let _ = window.update(cx, |_, w, cx| {
            room.update(cx, |s, cx| s.closed(Closing::Window, w, cx));
        });
    }
}
