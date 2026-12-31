import Toybox.Lang;
import Toybox.StringUtil;

// The boat's values as the watch last heard them (SPEC-0234), in SI units.

// How long after it was last heard a value still counts.
const STALE = 3000;

// The numbers of the values.
const AWA = 1;
const AWS = 2;
const TWA = 3;
const TWS = 4;
const TWD = 5;
const SOG = 6;
const COG = 7;
const HDG = 8;
const STW = 9;
const DEPTH = 10;
const DEPTH_KEEL = 11;
const DEPTH_SURFACE = 12;
const DISTANCE = 16;
const BEARING = 17;
const CROSS_TRACK = 18;
const TIME_TO_GO = 19;
const END_DISTANCE = 20;
const END_TIME = 21;
// Whether the boat has an active course: 1 or 0.
const COURSE = 22;

// What one count of a value is; null for a number the app does not know.
function stepOf(number as Number) as Float? {
    switch (number) {
        case AWA:
        case TWA:
        case TWD:
        case COG:
        case HDG:
        case BEARING:
            return 0.001;
        case AWS:
        case TWS:
        case SOG:
        case STW:
        case DEPTH:
        case DEPTH_KEEL:
        case DEPTH_SURFACE:
            return 0.01;
        case DISTANCE:
        case CROSS_TRACK:
        case TIME_TO_GO:
        case END_DISTANCE:
        case END_TIME:
        case COURSE:
            return 1.0;
    }
    return null;
}

class BoatData {
    // By number: the value, when it was heard, and whether it is from a replayed log.
    private var mValues as Dictionary<Number, Array> = {} as Dictionary<Number, Array>;
    private var mName as String = "";
    private var mNameAt as Number = 0;

    function initialize() {
    }

    // Takes one message. What is not one, and a number the app does not know, is ignored.
    function take(bytes as ByteArray, now as Number) as Void {
        if (bytes.size() < 2) {
            return;
        }
        if (bytes[0] == 1 || bytes[0] == 3) {
            for (var i = 1; i + 4 <= bytes.size(); i += 4) {
                var step = stepOf(bytes[i]);
                if (step == null) {
                    continue;
                }
                var count = bytes[i + 1] | (bytes[i + 2] << 8) | (bytes[i + 3] << 16);
                if ((count & 0x800000) != 0) {
                    count -= 0x1000000;
                }
                mValues[bytes[i]] = [count * step, now, bytes[0] == 3];
            }
        } else if (bytes[0] == 2) {
            try {
                mName = StringUtil.convertEncodedString(bytes.slice(1, null), {
                    :fromRepresentation => StringUtil.REPRESENTATION_BYTE_ARRAY,
                    :toRepresentation => StringUtil.REPRESENTATION_STRING_PLAIN_TEXT,
                    :encoding => StringUtil.CHAR_ENCODING_UTF8
                }) as String;
                mNameAt = now;
            } catch (e instanceof Lang.Exception) {
                // Not text.
            }
        }
    }

    // The value, or null when it has not been heard lately.
    function get(number as Number, now as Number) as Float? {
        var heard = mValues[number];
        if (heard == null || now - (heard[1] as Number) >= STALE) {
            return null;
        }
        return heard[0] as Float;
    }

    // Whether any value that still counts is from a replayed log.
    function replayed(now as Number) as Boolean {
        var heard = mValues.values();
        for (var i = 0; i < heard.size(); i++) {
            var value = heard[i] as Array;
            if (value[2] as Boolean && now - (value[1] as Number) < STALE) {
                return true;
            }
        }
        return false;
    }

    // The name of the next point; empty when it has not been heard lately.
    function name(now as Number) as String {
        return now - mNameAt < STALE ? mName : "";
    }

    function clear() as Void {
        mValues = {} as Dictionary<Number, Array>;
        mName = "";
    }
}
