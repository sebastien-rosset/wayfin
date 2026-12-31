import Toybox.Lang;

enum {
    RELEASE_NOTHING,
    RELEASE_PRESS,
    RELEASE_HOLD
}

// Tells a press of a button from a hold of it. Times are in milliseconds, as System.getTimer()
// gives them.
class Hold {
    private var mAfter as Number;
    private var mSince as Number?;

    function initialize(after as Number) {
        mAfter = after;
    }

    function press(now as Number) as Void {
        mSince = now;
    }

    // True once, when the button has been down long enough.
    function held(now as Number) as Boolean {
        var since = mSince;
        if (since == null || now - since < mAfter) {
            return false;
        }
        mSince = null;
        return true;
    }

    // What the release is: nothing after a hold, or with no press seen.
    function release(now as Number) as Number {
        if (mSince == null) {
            return RELEASE_NOTHING;
        }
        if (held(now)) {
            return RELEASE_HOLD;
        }
        mSince = null;
        return RELEASE_PRESS;
    }
}
