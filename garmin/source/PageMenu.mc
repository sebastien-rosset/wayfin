import Toybox.Application.Storage;
import Toybox.Lang;
import Toybox.WatchUi;

// The menu that holding UP opens (SPEC-0235). A choice is applied, kept and shown at once.

enum {
    PICK_KIND,
    PICK_ADD_PAGE,
    // A value of the page shown: PICK_VALUE plus its place.
    PICK_SPAN,
    PICK_ADD_VALUE,
    PICK_REMOVE_VALUE,
    PICK_EARLIER,
    PICK_LATER,
    PICK_REMOVE_PAGE,
    PICK_DEPTH_UNIT,
    PICK_DISTANCE_UNIT,
    PICK_VALUE = 100
}

const KIND_NAMES = ["Wind dial", "Numbers", "Trend", "Next point"];

function item(label as String, sub as String?, id as Number) as WatchUi.MenuItem {
    return new WatchUi.MenuItem(label, sub, id, null);
}

function pageMenu(pages as Pages, units as Units) as WatchUi.Menu2 {
    var page = pages.current();
    var menu = new WatchUi.Menu2({:title => page == null
        ? "Status" : "Page " + (pages.index() + 1).format("%d")});
    if (page != null) {
        var kind = page["k"] as Number;
        menu.addItem(item("Kind", KIND_NAMES[kind], PICK_KIND));
        if (kind == KIND_NUMBERS || kind == KIND_TREND) {
            var values = page["v"] as Array<Number>;
            for (var i = 0; i < values.size(); i++) {
                menu.addItem(item("Value " + (i + 1).format("%d"), labelOf(values[i]),
                    PICK_VALUE + i));
            }
            if (kind == KIND_TREND) {
                menu.addItem(item("Span", (page["m"] as Number).format("%d") + " min", PICK_SPAN));
            } else {
                if (values.size() < MOST_VALUES) {
                    menu.addItem(item("Add value", null, PICK_ADD_VALUE));
                }
                if (values.size() > 1) {
                    menu.addItem(item("Remove value", null, PICK_REMOVE_VALUE));
                }
            }
        }
        menu.addItem(item("Move earlier", null, PICK_EARLIER));
        menu.addItem(item("Move later", null, PICK_LATER));
        if (pages.size() > 1) {
            menu.addItem(item("Remove page", null, PICK_REMOVE_PAGE));
        }
    }
    if (pages.size() < MOST_PAGES) {
        menu.addItem(item("Add page", null, PICK_ADD_PAGE));
    }
    menu.addItem(item("Depth unit", units.feet ? "ft" : "m", PICK_DEPTH_UNIT));
    menu.addItem(item("Distance unit", units.kilometres ? "km" : "nm", PICK_DISTANCE_UNIT));
    return menu;
}

// A copy of a page, so that a change is checked before it replaces the page.
function copyOfPage(page as Dictionary) as Dictionary {
    var copy = {"k" => page["k"]};
    var values = page["v"];
    if (values != null) {
        copy["v"] = (values as Array).slice(0, null);
    }
    var span = page["m"];
    if (span != null) {
        copy["m"] = span;
    }
    return copy;
}

class PageMenuDelegate extends WatchUi.Menu2InputDelegate {
    private var mPages as Pages;
    private var mUnits as Units;

    function initialize(pages as Pages, units as Units) {
        Menu2InputDelegate.initialize();
        mPages = pages;
        mUnits = units;
    }

    function onSelect(chosen as WatchUi.MenuItem) as Void {
        var id = chosen.getId() as Number;
        var page = mPages.current();
        if (id == PICK_KIND || id == PICK_ADD_PAGE) {
            var menu = new WatchUi.Menu2({:title => "Kind"});
            for (var kind = 0; kind < KIND_NAMES.size(); kind++) {
                menu.addItem(item(KIND_NAMES[kind], null, kind));
            }
            choose(menu, id);
            return;
        }
        if (page != null && (id >= PICK_VALUE || id == PICK_ADD_VALUE)) {
            var choices = page["k"] == KIND_TREND ? TREND_CHOICES : NUMBER_CHOICES;
            var menu = new WatchUi.Menu2({:title => "Value"});
            for (var i = 0; i < choices.size(); i++) {
                menu.addItem(item(labelOf(choices[i]), null, choices[i]));
            }
            choose(menu, id);
            return;
        }
        if (page != null && id == PICK_SPAN) {
            var menu = new WatchUi.Menu2({:title => "Span"});
            for (var i = 0; i < SPANS.size(); i++) {
                menu.addItem(item(SPANS[i].format("%d") + " min", null, SPANS[i]));
            }
            choose(menu, id);
            return;
        }
        if (page != null && id == PICK_REMOVE_VALUE) {
            var changed = copyOfPage(page);
            var values = changed["v"] as Array;
            changed["v"] = values.slice(0, values.size() - 1);
            mPages.replace(changed);
        } else if (id == PICK_EARLIER) {
            mPages.move(-1);
        } else if (id == PICK_LATER) {
            mPages.move(1);
        } else if (id == PICK_REMOVE_PAGE) {
            mPages.remove();
        } else if (id == PICK_DEPTH_UNIT) {
            mUnits.feet = !mUnits.feet;
            Storage.setValue("feet", mUnits.feet);
        } else if (id == PICK_DISTANCE_UNIT) {
            mUnits.kilometres = !mUnits.kilometres;
            Storage.setValue("kilometres", mUnits.kilometres);
        }
        mPages.save();
        WatchUi.popView(WatchUi.SLIDE_IMMEDIATE);
    }

    private function choose(menu as WatchUi.Menu2, what as Number) as Void {
        WatchUi.pushView(menu, new ChoiceDelegate(mPages, what), WatchUi.SLIDE_IMMEDIATE);
    }
}

class ChoiceDelegate extends WatchUi.Menu2InputDelegate {
    private var mPages as Pages;
    private var mWhat as Number;

    function initialize(pages as Pages, what as Number) {
        Menu2InputDelegate.initialize();
        mPages = pages;
        mWhat = what;
    }

    function onSelect(chosen as WatchUi.MenuItem) as Void {
        apply(mPages, mWhat, chosen.getId() as Number);
        mPages.save();
        // This list and the menu under it.
        WatchUi.popView(WatchUi.SLIDE_IMMEDIATE);
        WatchUi.popView(WatchUi.SLIDE_IMMEDIATE);
    }
}

// What a choice from a list does to the pages.
function apply(pages as Pages, what as Number, choice as Number) as Void {
    if (what == PICK_ADD_PAGE) {
        pages.add(choice);
        return;
    }
    var page = pages.current();
    if (page == null) {
        return;
    }
    if (what == PICK_KIND) {
        pages.replace(newPage(choice));
        return;
    }
    var changed = copyOfPage(page);
    if (what == PICK_SPAN) {
        changed["m"] = choice;
    } else if (what == PICK_ADD_VALUE) {
        (changed["v"] as Array).add(choice);
    } else if (what >= PICK_VALUE) {
        // Monkey C does not assign through a cast.
        var values = changed["v"] as Array;
        values[what - PICK_VALUE] = choice;
    }
    pages.replace(changed);
}
