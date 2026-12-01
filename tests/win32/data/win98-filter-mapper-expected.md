# MAPPRB: expected results (written before the compile and the boot)

From #2193's text and the documented interface. None of it is measured.

- The made-up class: 80040154.
- Both CLSIDs give IUnknown, IFilterMapper and IFilterMapper2, and
  QueryInterface gives each from the other (one object). IFilterMapper3:
  80004002 (DirectShow 6.1 is older than it). Not sure of the sharing.
- 1 and 2: identical, none of the made-up keys there. HKCR\Filter,
  CLSID and the category: there. Not sure of HKCR\Filter on 98.
- 3 to 5: some error or S_OK. No guess.
- 7: the class and its InprocServer32 stay.
- 8: HKCR\Filter\{filter} with the name as its default value, and a
  Merit value under HKCR\CLSID\{filter}. 9 replaces both.
- 10 to 12: HKCR\CLSID\{filter}\Pins\{pin}, one value for each flag
  (dwords). ConnectsToFilter and ConnectsToPin only where given. No guess
  about what 12 leaves of 11.
- 13 to 16: a key for each type under the pin, named by its GUIDs.
- 17 to 19: no guess.
- 20 to 24: each instance gets a new GUID, unless 98's returns an error.
- 26: the pin's key goes. 27: the name, the merit and the pins go, and
  InprocServer32 stays.
- Nothing is expected where IFilterMapper2 puts filters, but a mapper
  that keeps both lists in step could write there.
- 30 to 35: an error, or a crash. A crash ends the log there.
