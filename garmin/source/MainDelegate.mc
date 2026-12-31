import Toybox.Lang;
import Toybox.System;
import Toybox.WatchUi;

// START records, UP and DOWN turn the pages, and holding UP opens the menu. Stopping takes two presses, because a bent wrist at a
// wheel or a winch can push a button by itself.
class MainDelegate extends WatchUi.BehaviorDelegate {
    private var mRecorder as Recorder;
    private var mStop as TwoPresses = new TwoPresses(3000);

    private var mPages as Pages;
    private var mUnits as Units;

    function initialize(recorder as Recorder, pages as Pages, units as Units) {
        BehaviorDelegate.initialize();
        mRecorder = recorder;
        mPages = pages;
        mUnits = units;
    }

    function onKey(event as WatchUi.KeyEvent) as Boolean {
        var key = event.getKey();
        if (key == WatchUi.KEY_UP || key == WatchUi.KEY_DOWN) {
            if (key == WatchUi.KEY_UP) {
                mPages.previous();
            } else {
                mPages.next();
            }
            WatchUi.requestUpdate();
            return true;
        }
        if (key != WatchUi.KEY_ENTER) {
            return false;
        }
        if (!mRecorder.hasRecording()) {
            mRecorder.start();
        } else if (mStop.press(System.getTimer())) {
            mRecorder.save();
        }
        WatchUi.requestUpdate();
        return true;
    }

    function onMenu() as Boolean {
        WatchUi.pushView(pageMenu(mPages, mUnits), new PageMenuDelegate(mPages, mUnits),
            WatchUi.SLIDE_IMMEDIATE);
        return true;
    }

    // A wet sleeve is not a swipe either.
    function onSwipe(event as WatchUi.SwipeEvent) as Boolean {
        return true;
    }

    // BACK does not leave the app while it records.
    function onBack() as Boolean {
        return mRecorder.isRecording();
    }

    // A wet sleeve is not a press.
    function onTap(event as WatchUi.ClickEvent) as Boolean {
        return true;
    }
}
