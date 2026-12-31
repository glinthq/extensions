# Chat Inbox

Open **Chat Inbox** from the status bar or the command palette. It gathers what waits for you in the chats and in Work of all open projects that are trusted, have Smart Mode on and allow the extension. Glint asks for access when you open the panel for the first time after each start. Until then there is no count and no notification, and a snooze that ends meanwhile is not announced later. Closing the tab leaves the count in the status bar active until Glint quits.

## Working through the list

- **Needs you** has chat questions, permission requests, forms and Work decisions. Requests of chats stand above tasks, because an agent stands still until it has an answer. Within each kind the one that waits longest comes first. A task waiting on its chat, or on a chat which that one started, appears once. A plan that is ready for your approval keeps its own row. A chat with independent requests can have several rows.
- **In progress** shows active work. **Idle** has queued tasks, tasks nobody works on and chats without a connection. **Planned** and **Snoozed** have the rest. Finished chats, completed tasks and idle schedules stay out of the list. The panel remembers which sections you opened or closed.
- The marks above the list filter it by agent, with the number of requests on each. Beside them are the projects and the groups of related chats, when there are several. A filter stays chosen while its chats rest, and a group of related chats as long as its first chat is open. The heading follows the filter. The status count always covers all projects. A plus sign means Glint could only read part of the list.
- A dot marks a decision you have not opened. What waits when you open a project for the first time starts as read.
- Open a question and choose an answer, or type one if the agent accepts text. You have four seconds to undo it.
- **Snooze** sets a decision aside until 09:00 local time tomorrow, next Monday or in a week. Days that coincide appear once. **Bring back** returns a decision early.

Glint draws the answer form and checks the current request again before delivery. Open the chat for permissions, special forms, remote sessions without reply controls, attachments, links and conversation history. Open the task for review and merge. Chat Inbox cannot grant access, run commands, follow URLs or merge changes.

## Keys and settings

Glint moves through the rows, opens them and answers with its own keys. Press ? in the panel to see them. Chat Inbox adds one, R to snooze the row until tomorrow.

The panel command is `chat-inbox.show`. Glint also provides `glint.extensions.refreshPanel`, `glint.extensions.undoPanelReply` and `glint.extensions.openPanelSource`.

- `chat-inbox.notifications` defaults to false. When enabled, Glint shows a local notification for a new decision and for one whose snooze ends. One decision is named by its title, several are counted. After a notification the next one waits 35 seconds and then has everything that came meanwhile and that you have not opened.
- `chat-inbox.language` defaults to `auto`, which follows Glint. Choose `en`, `ru`, `fr`, `ko` or `zh-TW` to override the words of the list, the snooze menu, the status bar and the notifications. Glint controls the tab and the answer form.

## Data and limits

The extension reads only the panel snapshot and its own settings. It has no network or project file access. It saves opaque keys with read and snooze marks, opaque keys of the projects it has seen, the day each was last there, and which sections are open. Chats without a stable session and identical simultaneous questions keep their marks for this session only. A repeated question after a restart may be indistinguishable from the original. Glint exposes counts for permissions and forms, so two successive requests of the same kind and count can look identical until the chat changes state.

Glint does not say when an agent asked. The age of a request counts from the moment the panel first saw it, and a request that was there before has no age. While one of those waits, the heading does not say how long the longest wait is. A task that waited before the panel looked counts from its last change. Dates in titles are not read as deadlines.

The list is paged. Up to 400 marks fit in each of the local and session records. Snoozes take priority. The mark of a decision in a closed project is dropped after 60 days, and the project then starts as read, as on the first day. With more than 400 active decisions, notifications pause until the panel can track the list again.

## Install from a folder

Requires Glint 0.13 or later. If the folder already contains `extension.wasm`, choose **Extensions: Install Extension from Location…** and select the folder. Keep it in place while linked.

To build from a checkout of the extensions repository, run these commands in `glint/chat-inbox`.

```sh
rustup target add wasm32-wasip2 --toolchain 1.100.0
cargo +1.100.0 build --locked --release --target wasm32-wasip2
cp target/wasm32-wasip2/release/chat_inbox.wasm extension.wasm
```

Run `cargo nextest run --locked`, `cargo fmt --check` and `cargo clippy --locked --all-targets -- -D warnings` in the same folder. After a change of the dependencies run `python3 third-party.py`. The store builds its own component from the locked sources.

## Credits

Adapted from [Bot Inbox](https://github.com/ablause/orca-bot-inbox/tree/d57e9c44b56fd65cfc061a9fc7a9602df3d7b69b) by ablause. The [MIT license](LICENSE) includes the original copyright notice. [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt) has the licenses of the libraries built into the component.
