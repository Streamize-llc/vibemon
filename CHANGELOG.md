# Changelog

## 0.12.0 · 2027-01-02

The first time in **Content** is something to play with, and your phone knows what this computer is doing.

**New**

- Someone new to **Content** meets a mascot instead of a page of explanation. Feed it an example product, look at the three posts that come out, and throw one to the channel. It takes under a minute, it can be skipped, and the products and posts in it are marked as examples.
- After that comes the channel: connect Threads right there, see which places you post to yourself, or go on without one. Then you choose your own products as before.
- If you already use Content, nothing changes and the scene does not open by itself. **See the intro again**, at the bottom of the page, plays it.
- On a computer that cannot draw in 3D, the three posts lie flat and everything else works the same.

**Your phone**

- The phone app can now say what it waits for: this computer is looking for content, is done for this week, or has not been asked to. One word is sent for it and it names no product. What is sent, and when, is in PRIVACY.md.

## 0.11.1 · 2027-01-02

From drafts to finished content: Vibemon now proposes what could bring new people to your product, and your own Claude Code or Codex makes it, as a video, a picture or cards.

**Content**

- The first page is **Content**. Every Monday it shows three proposals over all your products, each with its cover, who it is for and why somebody would send it on.
- Choose one and press **Make it**. Your own Claude Code or Codex opens in the product's folder, films the real product, draws the rest and puts the file together. You can watch it and keep working.
- Look at it to the end, ask for a change in your own words, and post it yourself. Vibemon saves the file, copies the words and opens the page for posting. Nothing is posted without you.
- Connect Threads on the same page, where you post, without going to Settings first.
- Say how far it went, and the next proposals lean on that. A form that failed twice is left out.
- Each piece has an address of its own for your product, so your site’s statistics can tell who came from it. Write the number down, and a form that brings people counts for more than one that is only seen.
- New comments under your own pieces come first, before looking for strangers to answer.
- Every number in a piece names where it is from, or the piece cannot be finished. A picture an image model drew says so.
- Ask for one at any time: `/vibemon` in Claude Code or `$vibemon` in Codex, and what you want to post.
- It needs Chrome, Edge, Brave or Chromium on the computer, and uses it without opening a window.
- Ideas are looked for once a week instead of once a day, in one run for up to three products. This hands over more than before, so you are asked again before it starts.
- **My board** is the second page now, and everything on it is as it was.

**Posts**

- Writing uses an account that is signed in. If you keep Claude Code or Codex in more than one folder, Vibemon only tried the usual one before and said you were not signed in.
- A long session is read further back, up to 60 of the last week's requests. Only its last eight were read before.
- Introductions follow the newest notes and your recent work, not a plan from months ago.
- Posts no longer tell a plan as if it were done, and answers no longer claim an experience you did not have.
- A post that says 3D, SHA-256 or "in closed testing" is no longer thrown away as an unproven number or a secret.

## 0.10.1 · 2027-01-01

Everything new in 0.10.0, listed below, and one fix.

**Fixed**

- If nobody was signed in, the buttons on the update screens did nothing, so "You're on the new version" could not be left. They work now. If you are on that screen in 0.9.0 or 0.10.0, quit Vibemon and open it again: this version is put in place when you quit.

**New since 0.9.0**

- Fifteen plugins drawn with dots, on your board, your phone and in the terminal.
- Type `vibemon` in a terminal to see your plugins there. Add what you want to see, and your own Claude Code or Codex makes one.
- In Claude Code it is `/vibemon`, in Codex `$vibemon`. Both are added to this computer now, and each has a switch in the settings.

## 0.10.0 · 2027-01-01

Plugins drawn with dots. They show on your board, on your phone and in the terminal.

**In the terminal**

- Type `vibemon` to see your plugins there. `vibemon cost` shows one, `vibemon list` names them all, and `vibemon --once` prints them and ends.
- Type what you want to see, such as `vibemon show what I spent today`, and your own Claude Code or Codex opens right there and draws it. Leave it with `/exit`, and the new plugin shows in its place. `vibemon new` asks what you want to see.
- Arrow keys choose one, Enter makes it large, and `q` leaves. What you add or tick there is on your board too.
- The app has to be open. What the terminal shows stays on this computer.

**One word: vibemon**

- `vibemon` in a terminal shows your plugins. `/vibemon` in Claude Code, or `$vibemon` in Codex, and what you want to see makes one. It was `/vibemon-plugin` before, which is gone.
- `/vibemon handoff` sums up a session for whoever goes on, now in every project without adding it to each. By itself, `/vibemon` says what it can do.
- You no longer have to switch them on. They are added when the first setup is finished. If you update, they are added after you have read what is new.
- Each has a switch in the settings, under the coding tools. Switched off, its command is removed and does not come back by itself. If you had switched the command for plugins off in an earlier version, switch it off once more: those versions kept no note of that.

**Fifteen new plugins in the market**

- My turn, Cost, Allowance, City, Timetable, Memory, To do, Deploys, Rocket, Hourglass, Race, Stars, Lines, Campfire and Jump, a small game.
- Cost is an estimate at the public list price, not your bill.
- Deploys and Stars ask GitHub and Vercel through your own `gh` and `vercel`, and only while they are on a board or in a terminal. One switch in the settings turns that off.
- Ask for dots or the terminal when you make a plugin of your own, and it shows there too.

**Fixed**

- The picture of your own plugin on a team's board never names a file.
- If another copy of the app held the connection to your coding tool when Vibemon started, making a plugin from that tool did not work until the next start. Now Vibemon tries again.
- On Windows, work in a second working tree of a repository now counts for that repository.

## 0.9.0 · 2026-12-31

Updates have their own full-window screens, and a downloaded update is put in place however you quit.

**Updates**

- When a new version is downloaded, the window shows it once with one line on what is better. "Maybe later" puts it off, and "Update ready" at the top brings it back.
- If you choose to update, you see how far the download is. The app closes and opens again by itself.
- If a version can no longer connect, the app says so and asks for the update before anything else. What you saved stays.
- After an update you read what changed, in the language of the app.
- If an update fails, the app says why and offers another try or the website.

**Fixed**

- On a Mac, quitting with Cmd+Q, from the menu or the Dock, or by shutting down did not put a downloaded update in place. Now it does.

## 0.8.0 · 2026-12-30

Connect your Threads account, and post from the app once you have looked it over. Live coders is now in the menu on the left.

**Posting to Threads**

- Connect your account under Marketing, "Social accounts". You sign in to Threads in your browser, and the sign-in never reaches VibeMon.
- Nothing goes out by itself. For every post you approve the account, the text and the time.
- The title picture can go up with the text. If the picture can't be made, nothing is posted.
- One day and seven days after a post went up, its views, likes and replies stand under it.
- If Instagram opens instead of Threads while you connect, the app now says what to do.
- X can't be connected yet. "Open in X" works as before.

**Live coders**

- It is in the menu on the left from the start. You no longer add it from the market first.
- A number beside it says that someone waved at you or wrote to you, also without the card on your board.

**Fixed**

- A post the network refused no longer counts as posted for the week, and the reason stands beside it.

## 0.7.0 · 2026-12-30

You can now make a plugin right from the Claude Code or Codex you already use.

**Make it in your coding tool**

- Press "Turn on" under "Make your own" and one command appears: /vibemon-plugin in Claude Code, $vibemon-plugin in Codex.
- Type what you want to see after the command. Your tool draws it, looks at the picture, fixes it and brings it into this app as a draft. You put it on the board yourself.
- It draws with a made-up week only. Your own records are never shown to the tool.
- Turn it off and both the command and the connection are gone.

**How plugins look**

- New plugins sit better on the board: one big sentence and a picture made of blocks.
- If the character covers words or a word is cut off, that is found and fixed while the plugin is being made.

**Fixed**

- On Windows the app could close by itself while it was starting.
- When several terminals finished at the same moment while the app was closed, part of the record could be lost.

## 0.6.0 · 2026-12-30

You don't have to code alone. Say hello to people who are coding right now, and talk.

**Live coders**

- Open "Live coders" under My plugins to see who is coding right now. Wave at someone.
- Once you have both waved, you can talk, and go on talking in VibeMon on your phone.
- Every day you both code is counted.
- You choose where you appear to be: your city, only your country, or not shown at all. You can change it at any time. Project names, sessions and code are never shown.
- You can hide or report someone. They are not told.

**Ask from Claude**

- Connect Claude under "MCP connection" and you can ask the Claude app on your phone "Is anything waiting for me?" while you are away.
- You turn on each project Claude may know about. All of them start off, and you can disconnect at any time.

**Menu bar**

- On a Mac there is one slime for each session at work, up to five.

## 0.5.0 · 2026-12-28

My board is now made of boxes that fit together without gaps, so any mix of plugins looks like one screen.

- Boxes fill the window. When you add or remove a plugin or resize the window, the others close the gap.
- With 13 plugins the board is about 40% shorter, so you see more at once.
- Plugins with strong colours are drawn in the app colour you chose. To get the old ones back, pick "Its own colours" under "Colours on the board" on the plugin's page.
- There are three sizes: Normal, Wide and Large. Set them in "Change the layout". The first plugin on your board becomes Large.
- The name, last update, refresh and edit buttons appear when you point at a box.
- "Make your own" moved to the end of the board.

The order, the plugins and everything you wrote in them stay as they were.

## 0.4.1 · 2026-12-27

You can sign in on a computer with an account you made with Apple on your phone.

- Press "Continue with Apple" on the first screen to get six digits. Type them into VibeMon on your phone and this computer is signed in.
- The digits work once, for five minutes, and stop working as soon as you say no on the phone.
- If you removed this computer on your phone, the app says why it is not connected and how to connect it again.

## 0.4.0 · 2026-12-27

25 new plugins are in the market. Most of them open as a full screen, and what you write or choose there stays.

**New plugins**

- Miss nothing: Left half done, Every AI at a glance, While you were away, Today’s cockpit
- Tell people: Yesterday and today, Client invoice, First ten members
- Look back: My year in review, Progress report, Diary of the day, Work calendar, Did the AI get worse?, School report card, Failures by day, Busy hours
- Use less: Make it a rule, Is the plan worth it?
- Fun: Pet that eats work, Logged like a run, Growing kingdom, Work newspaper, Work receipt, Game character sheet, Pixel office, Vibe building

**Choosing in the market**

- See the full screen drawn with your own records before you install it. What you try there comes along when you put it on the board.
- The list is sorted by what a plugin is for.
- For each plugin on your board you can choose whether it opens on your phone, keeps past days, and asks before it hands work to a session.
- "Change it by talking" makes a copy of your own to edit. What you wrote comes with it.

**Also**

- Every number is counted from the records on this computer. Looking at the new plugins uses no AI. A button that hands work to a session sends it only when you press it and agree.
- "Make it a rule", which shows what you said to your AI, opens on this computer only.
- Fixed: the button in the notice at the top of the market did nothing.
- Fixed: checking a plugin you made could measure words before it was drawn at the new width.

## 0.3.1 · 2026-12-27

From this version on you sign in with a Vibemon account. Google works today. Signing in reads and sends nothing by itself, and the records and settings on this computer stay as they are.

**Tell people: this week, for each product**

- There are three things to do in a week: post once, answer one person with the same problem, and look at the replies. Then that product is done for the week.
- The Claude Code or Codex you chose writes the post. It reads the last seven days of work and picks only what someone outside would care about. In a week with nothing to post, it says so.
- You choose the products first. Your AI then reads the project's description files and writes an introduction. An app, a website and a server folder can be one product.
- Ask for a change in one line, such as "shorter" or "start with a question", and go back to an earlier version.
- It opens a search for people with the same problem. Paste what one of them wrote and it drafts an answer without your product's name or a link.
- In a launch week it also writes for the places you add, such as Show HN, Product Hunt or GeekNews.
- Nothing goes to an AI before you press start. What is handed over is written where you choose the product and in "Post settings", and you can turn it off at any time.

**My board and plugins you make**

- The first screen is "My board". Choose cards such as the sessions waiting for you, work time this week and the AI allowance you have left. "Change the layout" lets you move and resize them.
- Say what you want in "Make your own", choose a look, and your Claude Code or Codex builds a small app, usually in a minute or two.
- It can have a full screen and its own window, keep what you write, read your records at set times and tell you when something is due. Reading again uses no AI.
- Each card says when it was updated, and one button reads that card again.
- A plugin of yours can hand work to an open session. You see who gets which words before it is sent.

**Phone and team**

- Turn on sync for a project to see this week's post, what is left, your board and your own plugins in the phone app.
- Team space is open. Each team has its own board, and only the projects and cards you turn on are shared. All of them start off. Inviting people needs a subscription.

**Also**

- "My work type" in Work records shows how you work as one of 16 types, from the session summaries on this computer. Only what you confirm is used for your posts.
- "Post settings" holds every setting about posts for a product. Use "Direction by account" when one account should differ.
- You can change the language at the top right of the first screen and in Settings.

## 0.2.1 · 2026-12-20

The first public version of Vibemon for the desktop, for macOS (Apple Silicon and Intel) and Windows.

- Reads the Claude Code and Codex sessions of the folders you choose, on this computer, and sorts them by project: where it stands, what the record confirms, open questions and the next step. Only masked summaries are kept.
- Shows what waits for you: sessions that need an approval, asked a question, stopped, or finished while you were elsewhere. The state comes from the tools themselves, never from a guess.
- Tells you once about a session that has been stopped for more than a minute.
- Keeps what the agent reported apart from what the record shows, such as passed tests, commits and pushes, and says what the record does not show.
- Counts the time the agents worked, without the time you were away.
- Writes X and Threads drafts and shows them the way they will look. Copy one or open it in the X or Threads composer.
- The slime in the menu bar moves while your agents work.
- With a Vibemon account and sync turned on for a project, its summary and open sessions show in the phone app. Every other project is only counted.
- Speaks English and Korean.
- Gets new versions in the background and puts them in place on restart. Turn this off in Settings → Updates.
- Windows may show one security warning on the first install.
