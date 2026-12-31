import Toybox.Lang;
import Toybox.WatchUi;

// START starts and stops the recording. While it records, the lower right button marks the helm, as
// a touch held on the screen does at any time (SPEC-0236). UP and DOWN turn the pages, and holding UP
// opens the menu.
class MainDelegate extends WatchUi.BehaviorDelegate {
    private var mRecorder as Recorder;
    private var mHelm as Helm;

    private var mPages as Pages;
    private var mUnits as Units;

    function initialize(recorder as Recorder, helm as Helm, pages as Pages, units as Units) {
        BehaviorDelegate.initialize();
        mRecorder = recorder;
        mHelm = helm;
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
        var does = pressDoes(mRecorder.hasRecording(), mRecorder.isRecording());
        if (does == PRESS_STARTS) {
            mRecorder.start();
        } else {
            mRecorder.stop();
            askWhatToDo(mRecorder);
        }
        WatchUi.requestUpdate();
        return true;
    }

    // Acted on at the press, which only the button gives: a swipe can also come as "back".
    function onKeyPressed(event as WatchUi.KeyEvent) as Boolean {
        if (event.getKey() != WatchUi.KEY_ESC || !pressLowerRight(mRecorder, mHelm)) {
            return false;
        }
        WatchUi.requestUpdate();
        return true;
    }

    private function changeHelm() as Void {
        mHelm.change();
        WatchUi.requestUpdate();
    }

    // A touch held, unlike a tap or a swipe, is meant.
    function onHold(event as WatchUi.ClickEvent) as Boolean {
        changeHelm();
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
