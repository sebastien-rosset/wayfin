import Toybox.Application.Storage;
import Toybox.Lang;

// The pages the wearer chose, kept on the watch (SPEC-0235).

const KIND_WIND = 0;
const KIND_NUMBERS = 1;
const KIND_TREND = 2;
const KIND_NEXT = 3;

const MOST_PAGES = 8;
const MOST_VALUES = 4;

// What a numbers page may hold, and a trend page, which takes no angles: a line would jump at north.
const NUMBER_CHOICES = [AWA, AWS, TWA, TWS, TWD, SOG, COG, HDG, STW, DEPTH, DEPTH_KEEL,
    DEPTH_SURFACE, DISTANCE, BEARING, CROSS_TRACK, TIME_TO_GO, END_DISTANCE, END_TIME];
const TREND_CHOICES = [AWS, TWS, SOG, STW, DEPTH, DEPTH_KEEL, DEPTH_SURFACE];
const SPANS = [10, 30, 60];

function newPage(kind as Number) as Dictionary {
    if (kind == KIND_NUMBERS) {
        return {"k" => kind, "v" => [SOG, TWS, DEPTH]};
    }
    if (kind == KIND_TREND) {
        return {"k" => kind, "v" => [TWS], "m" => 30};
    }
    return {"k" => kind};
}

function defaultPages() as Array<Dictionary> {
    return [newPage(KIND_WIND), newPage(KIND_NUMBERS), newPage(KIND_TREND), newPage(KIND_NEXT)]
        as Array<Dictionary>;
}

function validPage(page as Object?) as Boolean {
    if (!(page instanceof Dictionary)) {
        return false;
    }
    var kind = page["k"];
    if (kind == null || !(kind instanceof Number) || kind < KIND_WIND || kind > KIND_NEXT) {
        return false;
    }
    if (kind == KIND_WIND || kind == KIND_NEXT) {
        return true;
    }
    var values = page["v"];
    if (values == null || !(values instanceof Array) || values.size() < 1) {
        return false;
    }
    if (kind == KIND_TREND) {
        var span = page["m"];
        if (values.size() != 1 || TREND_CHOICES.indexOf(values[0]) < 0) {
            return false;
        }
        if (span == null || SPANS.indexOf(span) < 0) {
            return false;
        }
        return true;
    }
    if (values.size() > MOST_VALUES) {
        return false;
    }
    for (var i = 0; i < values.size(); i++) {
        if (NUMBER_CHOICES.indexOf(values[i]) < 0) {
            return false;
        }
    }
    return true;
}

// What was kept, or the pages of a new install when it cannot be used.
function validPages(kept as Object?) as Array<Dictionary> {
    if (!(kept instanceof Array) || kept.size() < 1 || kept.size() > MOST_PAGES) {
        return defaultPages();
    }
    for (var i = 0; i < kept.size(); i++) {
        if (!validPage(kept[i] as Object?)) {
            return defaultPages();
        }
    }
    return kept as Array<Dictionary>;
}

// The chosen pages and, after them, the status page, which cannot be removed.
class Pages {
    private var mList as Array<Dictionary>;
    private var mIndex as Number = 0;

    function initialize(list as Array<Dictionary>) {
        mList = list;
    }

    // The page shown; null for the status page.
    function current() as Dictionary? {
        return mIndex < mList.size() ? mList[mIndex] : null;
    }

    function index() as Number {
        return mIndex;
    }

    function size() as Number {
        return mList.size();
    }

    function next() as Void {
        mIndex = (mIndex + 1) % (mList.size() + 1);
    }

    function previous() as Void {
        mIndex = (mIndex + mList.size()) % (mList.size() + 1);
    }

    // A page of this kind after the one shown, which is then shown.
    function add(kind as Number) as Void {
        if (mList.size() >= MOST_PAGES) {
            return;
        }
        var at = mIndex < mList.size() ? mIndex + 1 : mList.size();
        var list = mList.slice(0, at);
        list.add(newPage(kind));
        list.addAll(mList.slice(at, null));
        mList = list as Array<Dictionary>;
        mIndex = at;
    }

    function remove() as Void {
        if (mIndex >= mList.size() || mList.size() == 1) {
            return;
        }
        var list = mList.slice(0, mIndex);
        list.addAll(mList.slice(mIndex + 1, null));
        mList = list as Array<Dictionary>;
        if (mIndex >= mList.size()) {
            mIndex = mList.size() - 1;
        }
    }

    // Moves the page shown one place, earlier for -1 and later for 1.
    function move(by as Number) as Void {
        var to = mIndex + by;
        if (mIndex >= mList.size() || to < 0 || to >= mList.size()) {
            return;
        }
        var page = mList[mIndex];
        mList[mIndex] = mList[to];
        mList[to] = page;
        mIndex = to;
    }

    function replace(page as Dictionary) as Void {
        if (mIndex < mList.size() && validPage(page)) {
            mList[mIndex] = page;
        }
    }

    // The values that trends are kept of.
    function trendValues() as Array<Number> {
        var values = [] as Array<Number>;
        for (var i = 0; i < mList.size(); i++) {
            if (mList[i]["k"] == KIND_TREND) {
                var number = (mList[i]["v"] as Array<Number>)[0];
                if (values.indexOf(number) < 0) {
                    values.add(number);
                }
            }
        }
        return values;
    }

    function save() as Void {
        Storage.setValue("pages", mList as Array<Storage.ValueType>);
    }
}
