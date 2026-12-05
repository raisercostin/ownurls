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

## Feedback round (user, 2026-12-05, verbatim)

> so for an url we also have a close moment that might be different than the last active moment. later we
> could filter by such dates. saved tab groups could also be current and archived. probably also all
> others. bookmarks.
>
> is strange that on person1 i see a 74125 but on right 26682 links.
>
> also how can i say search in all profiles.
>
> not sure what this line is for every url ever, last active first · the tree filters: ...
>
> anyway the confirmation of last import is by what is the first url shown that should be the latest

> move snapshots and captures under a settings cog rogether with: Chrome Snapshot, Session Buddy Scan,
> Backup, link to logs. show the logo instead of raiser urls. and put there the name of the app. should we
> keep it ownurls?

Done:
- Tree nodes count different links, the same number the list shows (Person 1: 26682 links in 74125
  places, the places on hover).
- An "All links" row at the top of the tree, selected by default, covers every profile and device.
- The description line is removed: the first link shown confirms the newest capture.
- The header shows the green target logo and "ownurls". The space name is in the tooltip and the menu.
- A settings cog holds:
  - Raw data: Snapshots, Captures, and the source filter;
  - Import: Snapshot Chrome, Scan Session Buddy;
  - Safety: Backup, Log.

Next:
- **Close time per url**, separate from last active:
  - exact from recently-closed (`closed_at`);
  - otherwise "closed between capture X (last seen open) and capture Y (gone)".
  - Later, filter by these dates (act53 facets).
- **Current / Archived for saved tab groups, bookmarks and the other nodes:** Archived means present in an
  earlier capture and deleted since. The items table already holds bookmarks and saved-group tabs from
  every import.

## Round 3 (user, 2026-12-05, verbatim)

> all should also have a counter and a reference to current space name can be made

> also other pages ... shouldn't be in an archived section of one of the above?

> the links button doenst make sense for now. Also pressing ownurls or logo goes home of course right?

> recently closed probably shouldnt exist as a special section since now we have that archived subsection
> in specific places? could be just a virtual node where we display again all from root but just the
> archival subsection. but wouldn't be simpler to have a switch above. archive:on|off ?

> then create an Internal section - so you're saying that the recently closed is a chrome section. so
> Internal > Chrome Recently Closed

Done:
- The "All links" row shows the space name and its link count. The count follows the Archived switch:
  58539 on, 41738 off.
- Other pages went from 621 to 1 url:
  - 614 were back/forward pages of tabs, now counted as places of their tab and listed in Links;
  - the rest went into new Archived parts of their own section (bookmarks, saved groups, recently closed,
    shortcuts, searches, downloads, top sites), from items of earlier captures.
- The Links button is gone. The logo and name go home: all links, no search, nothing selected.
- An **Archived: on / off** switch (default on, remembered in the browser). Archived parts stay in place in
  the tree. Off hides them from the tree, the counts, the list and the search.
- Chrome's own lists are grouped per profile under Internal: Chrome recently closed, searches typed,
  omnibox shortcuts, top sites.
- The tree cache key includes the program version, so a new build rebuilds tree.json. A stale cache had
  hidden the first version of the archived sections.

Rejected:
- **A virtual "archived only" node replaying the whole tree:** the switch is simpler, and it keeps
  archived pages where they belong.
- **Removing Recently closed now:** it is Chrome's only source of exact close times. It moves to Internal,
  and can go once the close time is a property of each link (next step above).

## Round 4 (user, 2026-12-05, verbatim)

> each url should also show provenience in terms of at least one position in tree. so there might be a
> main owner considered?
>
> also like in intellij/eclipse when you click on a url you want to see it where in tree was.
>
> unsolved is also the fact that we should probably show tabs in tree since a tab has multiple historical
> urls based on navigation. so basically in current form we show tabs not urls? having feature above might
> help on seeing how that stand. or maybe we should clarify "the journey" and the "history" from which is
> part (like 3rd link in a history of 10 urls navigated in a tab)

> i find it difficult to believe this 🎯📄 ownurls · raiser urls 2026-12-05 09:08 ... AMANTAWIN3 · this
> computer as stored in Google Sync (last updated 2026-08-07) › Current › ... · in 540 places

> and by the way places should not include duplicate identical data in multiple exports.

> or maybe we should have two counters.

Done:
- **Last active is a property of the link:** History foreground time is stored as `a` and no longer
  overwrites each place's own time. The row shows last active and, when it differs, "here <the place's
  time>".
- **Main place by meaning:**
  0. saved tab groups and bookmarks (intentional structure);
  1. this computer's open tab;
  2. another device's open tab;
  3. archived;
  4. history, journeys and Session Buddy (snapshots, not structure);
  5. Internal;
  6. other pages.

  The newest wins within a rank; a back/forward entry ranks after the tab that shows the page.
- **Two counters:**
  - **places**: distinct positions, keyed by url and the names of the path above it, so identical copies
    of a place from different exports count once;
  - **copies**: every occurrence.

  Example: the ownurls page has 51 places and 540 copies.
- **Synced device label:** shows the newer of Chrome's header date and the newest tab. The header said
  2026-08-07 while that device's tabs held pages from 2026-12-05.

Next:
- **Show in tree** (IntelliJ "select in project view"): expand to the main place and step through the
  other places with ‹ ›.
- **Position in the tab:** "page 3 of 10 in tab X". Name the concepts in the UI: link, tab, position,
  visit, journey.

## Round 5: opened / active / closed (user, 2026-12-05, verbatim)

> ce inseamna here ? ... daca inseamna first open we need a one word that show that start? - active -
> closed ? and we sort on active normally that shouldn't be the closed moment (particularly when is bulk)
>
> pt urls closed you can show also closed at:

> or detected by absence at a specific moment

Done:
- Three named times per link replace "here":
  - **opened**: the first time seen anywhere;
  - **active**: the last activity, which orders the list;
  - **closed**: either exact (Chrome's recently closed, `c`) or **gone by** (absent from the next
    capture, `cb`, computed for every archived device tab).
- Closing is not activity. Archived closed tabs take their last navigation as their time, and the close
  time moves to `c`, so a bulk close no longer moves links up.
- A link open somewhere now (a Current place) shows no close time. A close older than the last activity
  is hidden: the page was used again after it.
- On the real space:
  - ESBE: active 2026-12-03, opened 2026-11-08, open.
  - Goodreads Silozul: opened 19:01, closed 19:02.
  - Archived phone tabs: gone by the 2026-12-05 09:09 capture.
- Test `a_link_shows_when_it_opened_and_closed_but_closing_is_not_activity`.
