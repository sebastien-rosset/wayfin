import Toybox.Lang;
import Toybox.System;
import Toybox.Timer;
import Toybox.WatchUi;

const HOLD_AFTER = 1000;

// START starts and stops the recording and, held, marks the helm (SPEC-0236). UP and DOWN turn the
// pages, and holding UP opens the menu.
class MainDelegate extends WatchUi.BehaviorDelegate {
    private var mRecorder as Recorder;
    private var mHelm as Helm;
    private var mStart as Hold = new Hold(HOLD_AFTER);
    private var mTimer as Timer.Timer = new Timer.Timer();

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
        // START is acted on at its release, when it is known not to have been a hold.
        return key == WatchUi.KEY_ENTER;
    }

    function onKeyPressed(event as WatchUi.KeyEvent) as Boolean {
        if (event.getKey() != WatchUi.KEY_ENTER) {
            return false;
        }
        mStart.press(System.getTimer());
        mTimer.start(method(:onHeld), HOLD_AFTER, false);
        return true;
    }

    function onKeyReleased(event as WatchUi.KeyEvent) as Boolean {
        if (event.getKey() != WatchUi.KEY_ENTER) {
            return false;
        }
        mTimer.stop();
        var was = mStart.release(System.getTimer());
        if (was == RELEASE_PRESS) {
            pressed();
        } else if (was == RELEASE_HOLD) {
            changeHelm();
        }
        return true;
    }

    // The button is still down: the buzz says it can be let go.
    function onHeld() as Void {
        if (mStart.held(System.getTimer())) {
            changeHelm();
        }
    }

    private function pressed() as Void {
        var does = pressDoes(mRecorder.hasRecording(), mRecorder.isRecording());
        if (does == PRESS_STARTS) {
            mRecorder.start();
        } else {
            mRecorder.stop();
            askWhatToDo(mRecorder);
        }
        WatchUi.requestUpdate();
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
