# ql_deck

QL Deck is a window for administrators of shinqlx servers. The tab "Demos" shows the match recordings of shinqlx
(`.dm_sqx`), previews them in three dimensions and exports them as Quake Live demos (`.dm_91`). Further tabs are rcon
consoles and stats feeds of servers; those work with every server that offers the ZMQ interfaces, for example a minqlx
server, with or without recordings.

![A preview from behind a player in a round of Clan Arena: the map with its textures, rockets and rails, the team status, the head-up display, the player list, the moments, the chat and the time line](screenshots/preview.jpg)

```console
cargo build --release -p ql_deck
ql_deck [folder]
```

It is meant for Linux, macOS and Windows. Like `ql_rcon` and `ql_stats` it compiles ZeroMQ, so building it needs a C++
compiler and libclang. On Linux it also needs the headers of ALSA (`libasound2-dev` or `alsa-lib`). The window is drawn with the graphics card, through Vulkan, Metal, DirectX 12 or OpenGL.

The recordings come either from a folder of this machine ("Open folder…"), for example a copy of the recording
directory of a server including the `.json` files next to the recordings, or directly from a server over SSH.

## Connecting to a server

An empty demos tab offers to open a folder and lists the saved servers with a button for everything they can be
connected for.

"Connect…" asks what the connection is for: the recordings over SSH, an rcon console or the stats feed. A click on a
known connection fills the fields, a double-click connects at once. The name under "Save as" is optional; it is what the
tab is called, and "Save" stores the connection under it.

![The start page with the saved servers and the window "Connect to a server" for recordings over SSH](screenshots/connect.png)

| Connection | Needed                                    | Optional                             |
|------------|-------------------------------------------|--------------------------------------|
| Recordings | host, directory with the recordings       | user, port, key file, game directory |
| Console    | address and rcon port (`zmq_rcon_port`)   | password (`zmq_rcon_password`)       |
| Stats feed | address and stats port (`zmq_stats_port`) | password (`zmq_stats_password`)      |

The server needs `zmq_rcon_enable 1` for the console and `zmq_stats_enable 1` for the stats feed.

### Saved connections

Saved connections are files `servers/<name>.toml` in the configuration directory:

| System  | Configuration directory                 |
|---------|-----------------------------------------|
| Linux   | `~/.config/ql_deck`                     |
| macOS   | `~/Library/Application Support/ql_deck` |
| Windows | `%APPDATA%\ql_deck\config`              |

One file holds all connections of a server, in the tables `[ssh]`, `[rcon]` and `[stats]`; saving replaces only the one
shown. "Delete…" removes the whole file of the saved connection whose name is entered, after a second click to confirm.

**Passwords are stored in clear text.** On Linux and macOS only you can read the files; on Windows they are protected
by the permissions of your user directory.

The [server files of `ql_rcon` and `ql_stats`](../ql_rcon/README.md) are offered as well. QL Deck only reads them;
"Save" there stores a copy, with the password, in its own directory.

### Recordings over SSH

The directory is that of `qlx_demoDir`, absolute or relative to the home directory on the server. Whatever of user,
port and key file is left empty is decided by your OpenSSH configuration. The hosts of `~/.ssh/config` are offered as a
starting point. Only the name of such a host is remembered, so later changes in the configuration apply. That file is
never changed.

#### PuTTY

On Windows the saved sessions of PuTTY that reach a host over SSH are offered as well. QL Deck connects to them with
`plink`, which comes with PuTTY, so the session decides about user, port and key, and keys held by Pageant work. Only
the name of the session is remembered, and PuTTY is never changed. "Connect with PuTTY (plink)" uses `plink` for a host
that is typed in. `plink` is taken from the installation of PuTTY in `Program Files`, else from the `PATH`.

Before the first connection open the session once in PuTTY and accept its host key. As with `ssh`, nothing is asked: a
key with a passphrase has to be loaded into Pageant.

Requirements:

* The OpenSSH client `ssh` or the `plink` of PuTTY on this machine and a Linux or other POSIX server.
* A key that works without any question: passwords are not asked for yet, and a key with a passphrase has to be loaded
  into `ssh-agent`.
* A known host key: connect once with `ssh` in a terminal, or with PuTTY, to check and accept it.

A recording is downloaded as a whole before it is converted, which takes a while for large ones. The copy is kept in a
temporary directory until QL Deck switches to another source or ends.

## Tabs

Every connection gets a tab of its own, for the recordings of a server as well as for a console or a stats feed.
"×" closes a tab, and "New tab" opens another one for recordings, for example to see two folders side by side. Tabs can
be dragged into another order; the order is not saved. The connections stay open while another tab is shown. If the
tabs do not fit, their row scrolls. A dot beside a console or stats feed shows whether it is connected (green), still
connecting (orange) or given up (red); its title is underlined while there are messages that were not looked at.

## Consoles and stats feeds

In a console, `Enter` sends the typed command and the arrow keys bring back earlier ones. The last 1000 commands stay
across starts in the history file of `ql_rcon` for that server (`~/.ql_zmq_rcon-<host>.history`), which both tools
share; a command that holds a password is not kept, neither in the file nor for the arrow keys. The command line has the keyboard when the window is
activated and after a click into the output, so the next command can be typed at once; a selection with the mouse keeps
it where it is. A stats feed shows one line per event ("Summary") or the messages as JSON; the choice applies to the messages
already shown as well. Both can show the time of arrival and keep the latest 5000 messages or lines of replies.
"Reconnect" appears when a connection has been given up, for example after a wrong password.

![A stats feed in the summary view with the kills, medals and round results of a match](screenshots/stats.png)

### Completion

While a command is typed, a list above the command line offers what fits: commands, cvars with their descriptions,
values, maps, plugin commands and earlier commands. `↑` and `↓` choose an entry, `Tab` or a click takes it, `Esc`
closes the list. `Enter` always sends the line as it is typed. After `↑` has brought back an earlier command, the list
stays closed until the line is changed, so the arrows keep walking through the commands.

![An rcon console with replies of the server and the completions of "g_round" with their descriptions](screenshots/console.png)

The console knows the same as `ql_rcon`, see [its README](../ql_rcon/README.md). `help <command>` and `help cvarflags`
are answered without the server, and the answer to a cvar query is explained.

What a server has of its own comes from "Fetch completions", which asks it for its commands, cvars, maps and plugin
commands, and from the replies you see. QL Deck keeps this per server address in the folder `completions` of its
configuration directory, without passwords. It also reads, but never changes, what `ql_rcon` has collected: the lists
in the configuration directory of the ZMQ tools, and the server file of the same name if it names the same host. With
`fetch_completions = true` in that file the lists are fetched at every connection.

## What the demos tab shows

![The list of recordings with the requests to keep them and, beside it, the selected recording with its players](screenshots/demos.png)

A click on a heading sorts the list by that column, a second click turns the order around. At first the newest
recordings come first; recordings without a value in the sorted column come last either way.

The list holds start, map, game type, length, size and state of every recording, the newest first, and the reasons of the
requests to keep it. At first only finished recordings are listed. Without the check mark "Finished only" those without
an end appear as well: they are still running, the server crashed, or their `.json` file is missing or unreadable. The
list does not update itself; "Refresh" reads the folder again.

The search field keeps the recordings whose file name, map, game type or players hold every word typed into it.

Beside the list, a selected recording shows what it is, the buttons for the preview and the export of demos, who asked
for it and the players listed in its `.json` file, those who joined again only once. All players are chosen at first.
Players who stayed very briefly may be missing in the list; their demos are written as long as all players are chosen.
Without any listed player, demos are written for everyone.

## Preview

"Preview" or a double click on a recording shows it in a tab of its own: the map, the players with their names and the
direction they look in, their weapons, projectiles, explosions, items and doors, with sound. It is meant for looking
into suspicious situations and is no replacement for watching a demo in the game.

A preview begins with the countdown to the match, or with the begin of a recording that holds no start of a match. The
settings of the picture and the sound are in a window of their own, which "Picture and sound…" opens and closes and
which can be moved beside the window of QL Deck, to another screen as well. It is there from the start if textures,
models or sounds are missing.

* **Camera:** through the eyes of a player, behind a player ("Chase"), or free. Choose the player in the list. Dragging
  the picture or flying with the keys switches to the free camera.
* **Textures:** the map with its textures and its light, as far as they are found (see below). Without the check mark
  it is drawn in one color. Textures are drawn as the shader scripts of the game tell, with animation, scrolling,
  reflections, moving surfaces and sky. Fog is left out.
* **Models:** players with their animations, the weapons in their hands and lying around, your own weapon in first
  person, flying projectiles and their explosions. Players have the red or blue skin of their team, else the skin they
  chose. The items that lie around turn as in the game, without the glass around some of them. Without the check mark,
  or where a model is not found, players and items are blocks.
* **Sound:** weapons, hits, steps, jumps, voices, items, jump pads, teleporters and the sounds the server plays, quieter
  with distance and from the side they come from. The followed player is heard from the middle. Flying rockets, BFG
  shots and plasma and the sounds the map lets go on, such as wind, water or fire, go on while they are there. Sound is
  only played while the recording runs; there is no music.
* **Announcer:** before every round that was counted down "Round begins in", "3", "2", "1" and "Fight", which ends as
  the round starts. "Announcer" chooses the voice of the game: standard, female or evil. Recordings do not hold these
  announcements; QL Deck adds them. Other announcements of the game, like those about the score, are not heard.
* **View directions:** lines that show where the players look; they can be switched off.
* **Players:** those of the teams, red before blue ("By team"), with the living before the dead ("Alive first");
  without the check marks they are listed by their client numbers. Those who are out until the next round stay in the
  list. `↑` and `↓` follow the player above or below, passing over those who are not in the picture.
* **Follow killer:** if set under "Followed player", the view stays with the followed player for a while after a death
  and then goes to the killer, in first person or from behind, with the head-up display and the sound of that one. If the
  killer dies as well, it goes on to the next killer, and so on, until the followed player is back, such as in the next
  round. "Switch after" sets the while, 3 seconds unless changed. The player list, the moments and the messages stay with the followed player. After deaths without a killer, such
  as by falling, and where players killed each other, the view stays where it is, unless "Else anyone alive" is set: then
  it goes after the same time to a teammate who is alive, else to anyone alive, and from there on to their killer.
* **Team status:** in games of two teams, health and armor of everyone in the upper corners of the picture, red on the
  left and blue on the right at the same height, with the living first if "Alive first" is set. "Weapons and ammo" adds the
  icon of the weapon everyone holds and its ammunition, such as `12/60`. The second number is what players are armed with in
  Clan Arena, Domination, Attack and Defend and Red Rover, else what can be picked up, and never less than anyone
  carries in the recording. Recordings made before shinqlx noted what players are armed with show the most anyone
  carries there. `∞` stands for ammunition that never runs out.
* **Head-up display:** for the followed player in first person and from behind: health, armor and the ammunition of the
  held weapon at the bottom, the weapon bar and the running power-ups with their seconds. It follows the options of
  the game: three sizes like "HUD Style" (`cg_hudFiles`; "Normal" also with bars behind health and armor), the weapon bar
  left, right, at the bottom or in the classic form, or none (`cg_weaponBar`), and with or without places for weapons
  the player does not own (`cg_drawFullWeaponBar`). The weapon bar tells the ammunition of every weapon, faintly
  for those not owned. "Weapon bar stays" can let it show only for some seconds after a change of the weapon, and
  "Held weapon" leaves out the weapon and its ammunition between health and armor, which the bar tells as well.
  Ammunition of a fifth of the most or less is red. The icons are
  those of the game; where they are not found, the names are written. What the player has just picked up is named for
  three seconds above the name. It is built after the display of the game, not a copy of it: what the game also shows
  there, such as the head of the player, is missing. "Off" leaves one line with name, health, armor and weapon in first
  person.
* **Score and clock:** at the top, the score of red and blue, or of the leading two with their names in games without
  teams, and the time the match has been running, which stands still while the game is paused. Beyond the time limit it
  counts the overtime, and the last 30 seconds of a round are counted down below it. "Score and clock" switches it off.
* **Walls:** "Through walls" (under "Players") shows hidden players faintly, "See-through walls" makes the whole map
  transparent and shows it without textures.
* **Time line:** click or drag to move through the recording. The rounds are shaded, and it marks the same moments as
  the list "Moments"; resting the pointer on a mark tells what it stands for.
* **Pauses:** timeouts and pauses of the game are shaded orange on the time line. "Skip pauses", offered when the
  recording has any, lets playing jump over them; the export of a video offers the same.
* **Moments:** the countdown to the match (orange), the countdowns (blue) and ends (violet) of rounds, flags brought home
  with who carried them (light green), the kills of
  the followed player (green) and their deaths (red), or all kills with the free camera, and the requests to keep the
  recording (yellow) with their reasons, and the findings of the review of the server with the player and what was
  measured: suspicious ones (magenta) and the others (cyan). Where a recording holds no countdown, the start is listed
  instead. Deaths by changing the team are left out. A click jumps there, 2 seconds earlier for kills, requests and
  findings. The list follows the time of the recording; each kind can be hidden.
* **Messages:** below the picture, what the server had told up to the time shown: chat, team chat, tells, console
  lines and center prints. **Team chat and tells are hidden** until their check marks are set. Other messages sent to a
  single player, such as the answers of server plugins, are console lines and are shown. While a player is followed,
  only what reached them is listed, unless "Only the followed player's" is unchecked.
* Railgun trails are those of the game and end where the shot hit a player or a wall.
* Machinegun shots flash as a line along the view of the shooter to the first wall; the spread and what was hit are not
  shown.
* Shotgun blasts flash as a line for each of the twenty pellets, as the server traces them, with a mark where one meets a
  wall. Players do not stop the lines.
* **Remembered options:** the camera, "Picture and sound", the check marks of the player list, the moments and the
  messages, including team chat and tells, are the same in all previews and are kept in `settings.toml` for the next
  start. The free camera is not remembered, nor are the followed player, the speed and the marked section. Changes in
  the settings of an export are only for that video.

What the preview shows is what the server knew, not what a player saw on their screen. Positions between two frames of
the server are filled in.

### Export

"Export…" writes a video of the preview or demos for the game. It first shows the settings, then asks for a folder.
Existing files are never overwritten.

![The settings of a video export above a preview: section, size, camera, picture and sound](screenshots/export.jpg)

**Section:** at first the one between "Begin here" and "End here", which is shaded on the time line, or the whole
recording without these marks. Begin and end can be changed in the settings.

#### Demos

"Demos (.dm_91)" writes one demo for every stay of the chosen players, as described under
[Exporting demos](#exporting-demos). The demos of a section begin with what was valid there, and their names also tell
its begin and end, such as `<recording>_1m05s-2m10.500s_client03_<name>.dm_91`. A demo that exists under such a name
already is kept, also if its section began a fraction of a second elsewhere. Players who are not there in the section
get no demo.

#### Videos

"Video (.mp4)" writes what the preview shows:

* **Size and speed:** 720p or 1080p with 30 or 60 pictures per second, at the speed of the preview or another one.
* **Camera, picture and sound:** as in the preview, including the followed player, the check marks for the look, the
  names, the view directions, the team status, the head-up display, the volume and the announcer. Changes here leave the
  preview as it is.
* **Server messages:** chat at the bottom left, console lines at the top left (below the team status) and center
  prints in the middle, each for a few seconds. **Team chat and tells are switched off every time the settings are
  opened.** Console lines can hold messages to single players, such as the answers of server plugins. "Only the followed
  player's" leaves out what did not reach them.

The video holds no lists and no time line. The camera only moves on to another player when the followed one dies if
"Follow killer" is set, and a free camera stays where it is in the preview. Names and messages are visible in the video, so look at it before
passing it on.

* Needs the program [`ffmpeg`](https://ffmpeg.org) with the encoders `libx264` and `aac`, see below.
* Large sizes and long sections take a while: 1080p with 60 pictures can take longer than the section lasts. The
  preview can be used meanwhile.
* "Cancel" or closing the tab stops the export of a video and removes the unfinished file.

##### Installing ffmpeg

| System  | Command, for example                                                    |
|---------|-------------------------------------------------------------------------|
| Windows | `winget install --id Gyan.FFmpeg`                                       |
| macOS   | `brew install ffmpeg`, with [Homebrew](https://brew.sh)                 |
| Linux   | `sudo apt install ffmpeg`, `sudo pacman -S ffmpeg` or the like          |

On Fedora the encoder `libx264` comes with the `ffmpeg` of RPM Fusion. QL Deck looks for the program in the `PATH`, on
macOS also where Homebrew and MacPorts put it, and on Windows also where `winget` links it. The settings of a video
tell whether it was found, repeat these instructions otherwise, and offer "Check again" and "Choose ffmpeg…" for a
program anywhere else. A chosen program is remembered in `settings.toml`.

### Maps

The preview needs the map of the recording, and for textures, models and sounds the files of the game: `pak00.pk3` of the game or of
a server holds those of the original maps, Workshop items bring their own. It looks for them

1. in the folder chosen with "Map folder…" (in the window "Picture and sound", or "Choose map folder…" where a preview fails):
   a game or server directory with `baseq3` and Workshop items
   (`steamapps/workshop/content/282440`), or simply a folder with `.pk3` files,
2. on the server of the recordings, if they come over SSH. The "Game directory" of the connection says where, `qlds` in
   the home directory if left empty. The server needs `python3`. Only the one map, the textures, models and sounds
   that are needed and the shader scripts are fetched; the copies are kept in the cache directory of your system and fetched again when they change on the
   server. The first preview of a map therefore takes longer.

The chosen folder is remembered in `settings.toml` in the configuration directory.

## Keyboard

Everything can be reached without a mouse. `Tab` moves between buttons and fields, `Space` presses the marked one. On
macOS, `Cmd` takes the place of `Ctrl`. `F1` shows this list in the window.

| Keys                            | Effect                               |
|---------------------------------|--------------------------------------|
| `Ctrl+K`                        | Connect to a server                  |
| `Ctrl+PageUp`, `PageDown`       | Show the tab to the left or right    |
| `Ctrl+Shift+PageUp`, `PageDown` | Move the tab to the left or right    |
| `Ctrl+N`                        | Open another demos tab               |
| `Ctrl+W`                        | Close the tab                        |
| `Enter`                         | Connect, or send a command           |
| `Esc`                           | Close a window or the completions    |
| `F1`                            | Show the shortcuts                   |
| `Ctrl+Q`                        | Quit                                 |

In a demos tab:

| Keys             | Effect                                     |
|------------------|--------------------------------------------|
| `Ctrl+O`         | Open a folder                              |
| `F5`, `Ctrl+R`   | Refresh the list                           |
| `Ctrl+F`         | Search map or player                       |
| `Ctrl+U`         | Show or hide unfinished recordings         |
| `Ctrl+1` to `7`  | Sort by the first to seventh column        |
| `↑`, `↓`         | Select the recording above or below        |
| `Home`, `End`    | Select the first or last recording         |
| `Ctrl+A`         | Choose all players                         |
| `Ctrl+Shift+A`   | Choose no player                           |
| `Ctrl+T`         | Include or leave out team chat and tells   |
| `Ctrl+P`         | Preview the recording                      |
| `Ctrl+E`         | Export demos (`.dm_91`)                    |

In a preview:

| Keys               | Effect                                      |
|--------------------|---------------------------------------------|
| `Space`            | Play or pause                               |
| `←`, `→`           | 5 seconds back or ahead                     |
| `Shift+←`, `→`     | Previous or next kill                       |
| `PageUp`, `Down`   | Previous or next match or round countdown   |
| `,`, `.`           | One frame back or ahead                     |
| `-`, `+`           | Slower or faster                            |
| `Shift+R`, `R`     | Previous or next request                    |
| `Shift+F`, `F`     | Previous or next finding                    |
| `↑`, `↓`           | Follow the player above or below            |
| `C`                | Change the camera                           |
| `W`, `A`, `S`, `D` | Fly the camera, faster with `Shift`         |
| `E`, `Q`           | Fly up and down                             |
| `T`                | Textures                                    |
| `M`                | Models                                      |
| `V`                | Sound                                       |
| `P`                | Show or hide picture and sound              |
| `G`                | Team status                                 |
| `Shift+G`          | Weapons and ammo in the team status         |
| `U`                | Change the head-up display                  |
| `K`                | Follow killer                               |
| `Shift+K`          | Else follow anyone alive                    |
| `I`, `O`           | Begin or end the section here               |
| `Ctrl+E`           | Export a video or demos                     |
| `X`                | See-through walls                           |
| `H`                | Players through walls                       |
| `N`                | Names                                       |
| `L`                | View directions                             |

In a console or stats feed:

| Keys           | Effect                                      |
|----------------|---------------------------------------------|
| `Tab`          | Take the marked completion                  |
| `↑`, `↓`       | Choose a completion or an earlier command   |
| `Ctrl+A`       | Go to the start of the command line         |
| `Ctrl+E`       | Go to the end of the command line           |
| `Ctrl+Shift+A` | Select the whole command line               |
| `Ctrl+L`       | Clear the tab                               |

## Icon and application menu

The window carries its icon on Windows, macOS and X11. Wayland desktops and application menus on Linux take it from the
desktop entry instead:

```console
install -Dm755 target/release/ql_deck ~/.local/bin/ql_deck
install -Dm644 ql_deck/assets/ql_deck.desktop ~/.local/share/applications/ql_deck.desktop
install -Dm644 ql_deck/assets/ql_deck.svg ~/.local/share/icons/hicolor/scalable/apps/ql_deck.svg
```

On a Mac, `ql_deck/macos/bundle.sh VERSION OUT` builds `QL Deck.app` from the release builds of both processors
(`cargo build -p ql_deck --release --target aarch64-apple-darwin --target x86_64-apple-darwin`), one program for Apple
Silicon and Intel, and zips it into `OUT/QL Deck.zip`. The full CI run offers it for download, next to the program for
Windows and an archive for Linux with the program, the desktop entry and the icon.

The bundle has no signature from Apple, so macOS refuses to open it the first time. Open it once through "Open Anyway"
under System Settings → Privacy & Security, or remove the quarantine mark after unpacking:

```console
xattr -dr com.apple.quarantine "QL Deck.app"
```

## Exporting demos

"Export demos…" asks for a folder and writes one demo for every stay of the chosen players. Existing files are
never overwritten. Team chat and tells are left out unless "Include team chat and tells" is checked; other messages sent
to a single player, such as the answers of server plugins, stay in the demo, so look at a demo before passing it on.

The names of the demos and the handling of recordings of other versions are those of [`ql_demo`](../ql_demo/README.md).
