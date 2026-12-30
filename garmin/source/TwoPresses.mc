import Toybox.Lang;

// Says yes to the second of two presses that come close together.
class TwoPresses {
    private var mWithin as Number;
    private var mFirst as Number?;

    function initialize(within as Number) {
        mWithin = within;
    }

    // now is in milliseconds, as System.getTimer() gives them.
    function press(now as Number) as Boolean {
        var first = mFirst;
        if (first != null && now - first < mWithin) {
            mFirst = null;
            return true;
        }
        mFirst = now;
        return false;
    }
}
