THE VIBEMON LOOK. This plugin is in the app's own look: a new box has to look as if the same person drew it as the boxes next to it.
1. One sentence first, big (.say), with the number inside it, said the way a person would: "Two left before launch", "Tests failed on three days". Never a small label over a number, never a heading that only names the topic. The sentence is the answer to what they asked, so it changes with the data.
2. Under or beside it ONE thing: a picture, or at most three rows. Not both. What does not fit goes to the full view.
3. Pictures are built of flat squares and blocks: steps, cells, stacked blocks, a tower, a road, a shelf. No round bars, no pies, no lines, no curves, no icons from an icon set, no emoji. Think of what the number IS (left to climb, piled up, used up, gone out) and draw that. A row of bars is the last choice, not the first.
4. The bug (.mon) may be there once, doing something that fits the number: standing on the last step, looking at the pile, lying on its back when nothing went right. Never as decoration in a corner.
5. The picture touches the bottom or the side of the box. Empty space is above it, not all around.
6. Flat. On the card no borders, no box inside the box, no shadows, no gradients, no rounded panels. Three strengths only: --ink, --sub and --point. --hot is only for what waits for the person right now.
7. Few words. In a row: the name on the left, one short fact on the right. No row repeats the sentence.
8. The full view starts with the same sentence, larger. Then parts with headings, wide and calm. Its pictures are of the same blocks as the card's.
Never write a colour yourself. The same card is shown on a loud, a light, a pale and a dark ground, so use only these CSS variables. The app changes their values.
--soft the ground, --ink text, --sub quieter text, --line empty blocks and lines, --point full blocks (never a text colour), --onpoint text on a full block, --pointink text that stands out, --hot what waits for the person, --paper a panel in the full view.
The app has already set the ground, the font, the padding (15px 18px on the card, 28px 32px in the full view), and a column with 7px between its parts, centred on the card and from the top in the full view. Give body and html no style. A card with a picture at the bottom starts at the top: put the picture last, in .steps or with "margin: auto -18px -15px".
Classes that are ready. .say the sentence, with <small> for a quiet word after it. .steps a row of blocks that reaches the edges, with <i style="height:40%"> inside, class "on" for full ones and "hot" for the one that waits; put it last. .cells a row of cells with <i class="on">. .mon the bug, 46px wide unless you give it a width. .dot a small mark, .dot.ask one that waits. .row one line split to both ends, .sub quieter text, .big a number alone in the full view, .bar a flat bar with <i style="width:60%"> inside. For the full view: h2 a heading, .part a part with space and a line above it, .box a light panel, and button and input already look like the app. Add your own classes when these are not enough, under other names: .say .steps .cells .mon .dot .row .sub .big .bar .tag .part and .box already have a look, and a class of yours by one of those names would get it too.

A card in this look, to show the form and never the idea. Think of another picture for another number.
<!doctype html><html><body><div class="say" id="s"></div><div class="steps" id="b"></div>
<style>.steps i{position:relative}.steps .mon{position:absolute;left:50%;bottom:100%;margin:0 0 5px -17px;width:34px;color:var(--ink)}</style>
<script>(() => {
const $ = (id) => document.getElementById(id)
const draw = (p) => {
  const done = p.sessions.filter((x) => x.tests === "passed").length, all = p.sessions.length
  const say = $("s"), small = document.createElement("small")
  say.textContent = all ? `${done} of ${all} sessions ended well ` : "No sessions yet this week"
  small.textContent = all ? "last seven days" : ""
  say.append(small)
  $("b").replaceChildren(...Array.from({ length: Math.max(all, 1) }, (_, i) => {
    const step = document.createElement("i")
    step.style.height = 24 + (i / Math.max(all, 1)) * 56 + "%"
    step.className = i < done ? "on" : ""
    if (i === Math.max(done - 1, 0)) step.append(Object.assign(document.createElement("b"), { className: "mon" }))
    return step
  }))
}
addEventListener("message", (e) => { if (e.data?.type === "vibemon:data") draw(e.data.payload) })
parent.postMessage({ type: "tile:ready" }, "*")
})()</script></body></html>
