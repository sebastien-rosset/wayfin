import Toybox.Lang;

// A point every 30 s of each value a trend page names, for an hour (SPEC-0235).

const TREND_EVERY = 30000;
const TREND_KEPT = 120;

class Trends {
    private var mLines as Dictionary<Number, Array> = {} as Dictionary<Number, Array>;
    private var mLast as Number?;
    // Whether the lines are of a replayed log.
    private var mReplayed as Boolean = false;

    function initialize() {
    }

    // Adds a point when one is due; a value that is not heard leaves a gap.
    function sample(data as BoatData, numbers as Array<Number>, now as Number) as Void {
        var last = mLast;
        if (last != null && now - last < TREND_EVERY) {
            return;
        }
        mLast = now;
        // Replayed and live points never share a line. With nothing heard, the lines stay what they
        // were.
        var replayed = data.replayed(now);
        var heard = replayed;
        for (var i = 0; i < numbers.size() && !heard; i++) {
            heard = data.get(numbers[i], now) != null;
        }
        if (heard && replayed != mReplayed) {
            mLines = {} as Dictionary<Number, Array>;
            mReplayed = replayed;
        }
        // A value no page names any more would come back with old points drawn as recent.
        var named = mLines.keys();
        for (var i = 0; i < named.size(); i++) {
            if (numbers.indexOf(named[i]) < 0) {
                mLines.remove(named[i]);
            }
        }
        for (var i = 0; i < numbers.size(); i++) {
            var line = mLines[numbers[i]];
            if (line == null) {
                line = [] as Array;
            }
            line.add(data.get(numbers[i], now));
            if (line.size() > TREND_KEPT) {
                line = line.slice(1, null);
            }
            mLines[numbers[i]] = line;
        }
    }

    function replayed() as Boolean {
        return mReplayed;
    }

    // The points of the last so many minutes, the oldest first.
    function line(number as Number, minutes as Number) as Array {
        var line = mLines[number];
        if (line == null) {
            return [] as Array;
        }
        var count = minutes * 60000 / TREND_EVERY;
        return line.size() > count ? line.slice(line.size() - count, null) : line;
    }
}
