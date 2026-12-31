# Chat Inbox

Open **Chat Inbox** from the status bar or the command palette. The first time, Glint asks for access. In a trusted project with Smart Mode on, the panel opens on the right. It follows live chats and Work in all open projects that allow the extension. Closing the tab leaves the count active for the session.

## Working through the list

- **Needs you** includes chat questions, permission requests, forms and Work decisions. A task waiting on its chat appears once. A chat with independent requests can have several rows.
- **In progress** shows active work. Expand **Waiting**, **Planned** or **Snoozed** for the rest. Finished chats, completed tasks and idle schedules stay out of the list.
- Filter by project, related chats or a single chat. The heading follows the filter. The status count always covers all projects. A plus sign means Glint could only read part of the list.
- Within a section, deadlines come first, then older items. A dot marks a new decision. The first snapshot starts as read. An overdue date takes precedence over failed checks, then an upcoming date and the pull request state. Expand the row for details.
- For an ordinary question, choose an answer or type one if the agent accepts text. A star marks a suggestion. For several questions use Glint’s **Next**, **Previous** and **Skip** controls. Press **Submit** to send. **Undo** is available for four seconds.
- **Tomorrow** sets a decision aside until 09:00 local time. **Snooze** also offers next Monday and a week from today. Days that coincide appear once. Use **Bring back** to return a decision early.

Glint owns the answer form and checks the current request again before delivery. Open the chat for permissions, special forms, remote sessions without reply controls, attachments, links and conversation history. Open the task for review and merge. Chat Inbox cannot grant access, run commands, follow URLs or merge changes.

## Keys and settings

Use J and K to move, Enter to open a row, Esc to close it, R for tomorrow and ? for help. Glint handles number keys in its question controls. To bind C to the selected chat or task, add this entry to your keymap.

```json
{ "key": "c", "command": "glint.extensions.openPanelSource", "when": "ExtensionPanel && !Input" }
```

The panel command is `chat-inbox.show`. Glint also provides `glint.extensions.refreshPanel` and `glint.extensions.undoPanelReply`.

- `chat-inbox.notifications` defaults to false. When enabled, Glint shows a local notification on new arrivals and automatic returns. A single arrival includes its title. Multiple arrivals share a count. Glint limits notifications to one per 30 seconds.
- `chat-inbox.language` defaults to `auto`, which follows Glint. Choose `en`, `ru`, `fr`, `ko` or `zh-TW` to override inbox labels. Glint controls the tab, native forms and menus.

## Data and limits

The extension reads only the panel snapshot and its own settings. It has no network or project file access. Only opaque preference keys and read or snooze marks are saved. Chats without a stable session and identical simultaneous questions keep their marks for this session only. A repeated question after a restart may be indistinguishable from the original. Glint exposes counts for permissions and forms, so two successive requests of the same kind and count can look identical until the chat changes state.

Ages use the times available from Glint. Deadline hints recognize English, French and Russian dates in titles and questions. Numeric dates with slashes are day first. Relative words count for two days. On very large snapshots the panel scans a prefix of each text to fit Glint’s time limit. The list is paged. Up to 1,024 marks fit in each of the local and session records. Snoozes take priority. When more than 1,024 decisions are active, arrival notifications pause until the panel can track the list again.

## Install from a folder

Requires Glint 0.12 or later. If the folder already contains `extension.wasm`, choose **Extensions: Install Extension from Location…** and select the folder. Keep it in place while linked.

To build from a checkout of the extensions repository, run these commands in `glint/chat-inbox`.

```sh
rustup target add wasm32-wasip2 --toolchain 1.100.0
cargo +1.100.0 build --locked --release --target wasm32-wasip2
cp target/wasm32-wasip2/release/chat_inbox.wasm extension.wasm
```

Run `cargo nextest run --locked`, `cargo fmt --check` and `cargo clippy --locked --all-targets -- -D warnings` in the same folder. The store builds its own component from the locked sources.

## Credits

Adapted from [Bot Inbox](https://github.com/ablause/orca-bot-inbox/tree/d57e9c44b56fd65cfc061a9fc7a9602df3d7b69b) by ablause. The [MIT license](LICENSE) includes the original copyright notice.
