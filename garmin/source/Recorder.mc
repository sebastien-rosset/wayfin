import Toybox.Activity;
import Toybox.ActivityRecording;
import Toybox.Lang;
import Toybox.SensorLogging;
import Toybox.System;

// One activity recording with the raw accelerometer and gyroscope samples in its FIT file.
class Recorder {
    private var mSession as ActivityRecording.Session?;
    private var mStarted as Number = 0;
    private var mFailed as Boolean = false;

    function initialize() {
    }

    // Whether the watch is taking samples now. The system can stop a session by itself.
    function isRecording() as Boolean {
        var session = mSession;
        return session != null && session.isRecording();
    }

    // Whether there is a session that is not saved yet, running or not.
    function hasRecording() as Boolean {
        return mSession != null;
    }

    function hasFailed() as Boolean {
        return mFailed;
    }

    function seconds() as Number {
        return isRecording() ? (System.getTimer() - mStarted) / 1000 : 0;
    }

    function start() as Void {
        if (mSession != null) {
            return;
        }
        var logger = new SensorLogging.SensorLogger({
            :accelerometer => {:enabled => true},
            :gyroscope => {:enabled => true}
        });
        var session = ActivityRecording.createSession({
            :name => "Sailing",
            :sport => Activity.SPORT_SAILING,
            :sensorLogger => logger
        });
        mFailed = !session.start();
        if (!mFailed) {
            mSession = session;
            mStarted = System.getTimer();
        }
    }

    function save() as Void {
        var session = mSession;
        if (session == null) {
            return;
        }
        session.stop();
        mFailed = !session.save();
        // A session that would not save is kept, to try again.
        if (!mFailed) {
            mSession = null;
        }
    }
}
