// The app's own update, over the whole window: the same yellow sky as the
// sign-in page. A version that must update shows nothing else until it does.
// A version that may wait asks once and can be put off.
import { B, E, S } from "../kit";
import { word } from "../art";
import { lang, tr } from "../i18n";
import news from "../whatsnew.json";
import { checkpoint, sprite, world } from "./world";
import "./update.css";

export type Cover =
  "required" | "offer" | "loading" | "switching" | "done" | "failed" | "";
/** What the person did here since the window was drawn. */
export const up = {
  /** The new version is being shown to them. */
  offer: false,
  /** They pressed update and have not left the screen since. */
  asked: false,
};
type Words = Record<string, string[] | undefined>;
const spoken = (words: Words | undefined) => words?.[lang()] ?? words?.en ?? [];

/** Which screen covers the window now, if any. */
export function cover(): Cover {
  const u = S.R.live.update;
  if (u.phase === "installing") return "switching";
  if (u.going) return "loading";
  const busy = ["checking", "downloading"].includes(u.phase);
  if (
    up.asked &&
    !busy &&
    (u.error || !["ready", "available"].includes(u.phase))
  )
    return "failed";
  if (u.required) return "required";
  if (u.after) return "done";
  if (up.offer && u.version && ["ready", "available"].includes(u.phase))
    return "offer";
  return "";
}
/** The window came to the front. A version not put off is shown, once. */
export function meet() {
  const u = S.R.live.update;
  if (up.offer || u.phase !== "ready" || u.later || S.R.setup < S.R.done)
    return false;
  return (up.offer = true);
}

const bar = (n: number) =>
  `<div class="upFlag">${checkpoint}</div><div class="upTrack" role="progressbar" aria-label="${tr("Update progress")}" aria-valuemin="0" aria-valuemax="100" aria-valuenow="${n}">${Array.from({ length: 40 }, (_, i) => `<i${i < n * 0.4 ? ' class="on"' : ""}></i>`).join("")}</div><div class="upRun" aria-hidden="true" style="--at:${n / 100}">${sprite("rosy")}</div>`;
const count = (big: string, small: string) =>
  `<div class="upNum"><strong>${big}</strong><small>${small}</small></div>`;
const act = (main: [string, string], other?: [string, string]) =>
  `<div class="upAct">${B(main[0], main[1], "upMain")}${other ? B(other[0], other[1], "upOther") : ""}</div>`;

function words(kind: Cover): [title: string, line: string, rest: string] {
  const u = S.R.live.update;
  switch (kind) {
    case "required":
      return [
        tr("You need to update"),
        tr(
          "The server has changed, so this version can't connect any more.<br>Everything you saved stays as it is.",
        ),
        act(
          [tr("Update Vibemon"), "updateInstall"],
          [tr("Quit Vibemon"), "quit"],
        ),
      ];
    case "loading":
      return [
        tr("Getting the new version"),
        tr("Vibemon reopens by itself when it is ready."),
        bar(u.progress) + count(u.progress + "%", tr("Just a moment")),
      ];
    case "switching":
      return [
        tr("Switching to the new version"),
        tr("Vibemon will reopen in a moment."),
        bar(100) +
          count(
            tr("Almost there"),
            tr("The window closes for a moment and opens again"),
          ),
      ];
    case "done": {
      const lines = spoken((news as Record<string, Words>)[u.current]);
      return [
        tr("You're on the new version"),
        lines.length
          ? tr("Here is what changed.")
          : tr("Version {version}", { version: E(u.current) }),
        (lines.length
          ? `<div class="upNews">${lines.map((l) => `<p>${E(l)}</p>`).join("")}</div>`
          : "") + act([tr("Continue to Vibemon"), "upSeen"]),
      ];
    }
    case "failed":
      return [
        tr("Couldn't update"),
        E(u.error) || tr("Check your internet connection and try again."),
        act(
          [tr("Try once more"), "updateInstall"],
          [tr("Download it from the website"), "upSite"],
        ),
      ];
    default: {
      const first = u.notes
        .split("\n")
        .map((l) => l.replace(/^[-*]\s+/, "").trim())
        .find(Boolean);
      return [
        tr("A new version is here"),
        E(
          spoken(u.words)[0] ??
            first ??
            tr("Version {version}", { version: u.version }),
        ),
        act(
          [tr("Update now"), "updateInstall"],
          [tr("Maybe later"), "upLater"],
        ),
      ];
    }
  }
}
export function updateCover(kind: Cover) {
  const [title, line, rest] = words(kind);
  // Someone who chose to update can go back to work while it downloads.
  const leave =
    !S.R.live.update.required && ["loading", "failed"].includes(kind);
  const sky = world(0).replaceAll(
    'preserveAspectRatio="none"',
    'preserveAspectRatio="xMidYMax slice"',
  );
  return `<section class="up up-${kind}" tabindex="-1" data-pane="1" role="alertdialog" aria-modal="true" aria-label="${title}">${sky}<div class="upDrag" data-drag></div>${leave ? B("×", "upLater", "upClose", tr("Close")) : ""}<div class="upHead">${word}<h1>${title}</h1><p>${line}</p></div>${rest}</section>`;
}
