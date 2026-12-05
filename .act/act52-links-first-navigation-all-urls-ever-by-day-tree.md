## User thoughts (verbatim, 2026-12-05)

> nope on session buddy sessions are also snapshots. tab groups even deleted ones are an intentional
> attempt to structure/group.
>
> so when i'm looking i start from the last ones per days (like in timelines in immich or google photos
> or picasa) because it was like some days ago (if is recent) other than that remember some words (site,
> from title, content, etc)
>
> probably we can keep the structure for ow but have two sections current and archived (not a good word
> delted). so for example if i go on one plus device i can see a current and an archived and in the
> archived the reunion of what was on that device.
>
> anyway
> 1. i'm looking in general for urls so first is search and find all urls.
> 2. starting with last
> 3. i could filter if i select a node in tree
>
> i'm not sure what the search section is since i already have the current space (should be renamed to
> Links or sites? or Pages?)
>
> the tree is a way to filter out. and urls could belong to multiple nodes in tree because the tree could
> have in the future also for example tag view (virtual nodes). is good for classification and also
> presenting various taxonomies on the same space. in the future could also have independent filters like
> in websites facet navigation.(add an act)
>
> so basically in this Links i should see ALL links not only current. the reunion of all. filter
> subselects only the ones filtered by tree and words, while search jumps to them.
>
> moments and sources might be combined as two sub-tabs or same and should be under an Raw data?

Earlier the same day: the main jobs are (a) the courage to close tabs and (b) finding a page again. Where a
tab is now (for example, still on the phone) does not matter.

## Trigger

Chrome's local copy of the OnePlus tabs dropped from 4975 to 2 in the 2026-12-05 import. The phone has not
synced since 2026-10-03. The Space tree shows only the newest import, so the tabs vanished from it,
although the space holds every capture.

## Model

- **Pages** are the atoms. Their context is device, profile, window, tab group and tab history.
- **Snapshots** are Chrome captures and Session Buddy sessions, both of the same kind.
- **Intentional structure** means tab groups (open, closed or deleted), bookmark folders, and later
  Delicious tags.
- **Trails** are tab history, visit chains (`from_visit`, `opener_visit`, transition), Chrome journeys
  and send-tab-to-self.

## Design

- **Links** (rename of Space; Search merges into it): every url ever, the union of all captures.
  - Sorted by last seen, newest first, grouped by day like a photo timeline.
  - Words and a tree node filter, narrowing the list. Find jumps to the next match without narrowing.
- **The tree is both data and filter** (user, 2026-12-05: "a tree is both set of filters and data. because
  inside each we have subcategorizations but also a filter of all urls").
  - As data, each node is a place in the structure with its own sub-categories: windows in a device,
    groups in a window, tabs in a group, history in a tab. Each node shows its count.
  - As a filter, selecting a node narrows Links to every url beneath it, at any depth, combined with the
    words.
  - A url can sit under many nodes (and, with act53, under several taxonomies).
  - Each device, window and group node has two parts:
    - **Current:** in that container's newest capture;
    - **Archived:** the union of everything ever in it and not current.
  - Example: OnePlus → Archived holds the 4975 tabs, whatever Chrome holds today.
- **Raw data** tab with two sub-tabs:
  - **Captures:** today's Sources, meaning imports and backups;
  - **Snapshots:** today's Moments.

  It is for checking and trust, not daily use.
- Naming: Links (or Pages), Current / Archived (Earlier as the softer option), Captures, Snapshots.
  Internal names (space, source, moment, base/mirror) stay out of the main UI.

## Open questions

- Day grouping by last seen (proposed: "I had it open a few days ago") or first seen?
- Current = the device's newest capture (proposed: honest; the rest is one click away in Archived)?

## Rejected options

- **The tree built from the newest capture only (today's Space):** pages vanish when Chrome drops them
  (the OnePlus case). The tree keeps its structure, but over the union of all captures, with Current and
  Archived.
- **The tree as filters only, with no structure of its own:** the user corrected this. The
  sub-categories are data too, the intentional structure, and they help classify.
- **"Deleted" as the name of the past section:** the user rejected it. Nothing is deleted; Archived is
  what was there before.
- **Session Buddy sessions as curated collections:** they are snapshots, the same kind as Chrome
  captures. Tab groups are the intentional structure.
- **Separate Search and Space tabs:** they duplicate each other. One Links list with filtering and find
  covers both.
- **The fullest-copy-per-device fix only (proposed earlier the same day):** it patches the tree for one
  case. A union of all captures with a Current / Archived split solves it for every device and
  container.

## Last active (user, 2026-12-05, verbatim)

> if there is a way to know when an url was last "seen" and not just loaded by browser in a tab that would
> be perfect. let's have the concept of a url being active. active is initially when is started. but any
> navigation and show for some seconds (so focused and stayed for some seconds, maybe clicked, scrolled)
> that should count also as active. so we want to sort by last active first

> that 5-second should be configurable but with a sensible default. maybe browsers have optimizations and
> do not show as active all 4000 tabs except when they are actually selected.

- Last active is the latest of three times:
  - the tab's current navigation, which marks when it started;
  - the tab's `last_active_time` from Chrome's session files, set when the user switches to it;
  - a History visit with `foreground_ms` of at least `active_seconds`, taken at the end of that time.
    The threshold comes from the user config and defaults to 5.
- Chrome adds foreground time only while a tab is visible, and restored tabs keep their original
  navigation time, so background or restored tabs don't count as active.
- Chrome stores no clicks or scrolling. Foreground time is its measure of attention.
- Foreground times exist only for recent visits (4065 of 56975 visits on 2026-12-05). Phone tabs have
  navigation times only.

## Done (2026-12-05)

- Each device node is split into Current and Archived. Devices that appear only in earlier captures
  show with Archived alone. Session Buddy gets "Snapshots · latest": the latest snapshot as Current,
  pages last seen in earlier snapshots as Archived.
- An "Other pages" root holds every url no other node does, so the tree's union covers every url.
- The Links list, ordered by last active, shows each url once with its number of places and a header
  per day. Tree order keeps every place.
- The tabs are Links, then Raw data with Snapshots and Captures. Search is merged into Links.
- On the real space: OnePlus has 2 current pages and 3408 archived (its 4975 tabs hold 3410 different
  urls). Links holds 56358 urls. Tests `last_active_lists_each_url_once_with_its_places`; 44 tests pass.
- Still open: act53 (facets, virtual taxonomies). The old Search code is hidden, not removed.
