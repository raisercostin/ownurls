## User request (verbatim, 2026-12-05)

> the tree is a way to filter out. and urls could belong to multiple nodes in tree because the tree could
> have in the future also for example tag view (virtual nodes). is good for classification and also
> presenting various taxonomies on the same space. in the future could also have independent filters like
> in websites facet navigation.(add an act)

## Direction

- **Virtual taxonomy nodes** in the tree, several taxonomies over the same pages. A url can appear under
  many nodes.
  - by structure: device / profile / window / tab group (Current and Archived);
  - by curation: bookmark folders, tab group names, later Delicious tags;
  - by Chrome's own grouping: journeys (history clusters);
  - by site: host and domain;
  - by time: year, month, day.
- **Facets** are independent filters that combine, as in shop navigation. Each value shows a count
  (counts as orientation).
  - device, profile;
  - kind or state: open, closed, saved in a group, bookmarked, visited only;
  - host;
  - date range (last seen);
  - source kind: Chrome, Session Buddy, Delicious.
- Facets and a tree node intersect with the word filter. The Links list stays the union of all pages,
  narrowed.

## Rejected options

- **One fixed hierarchy (device → window → group → tab):** a page belongs to many classifications at
  once, so a single tree forces one view and hides the others.
- **Facets only, without a tree:** the tree shows the user's own intentional structure (groups,
  folders), which flat facets lose.
