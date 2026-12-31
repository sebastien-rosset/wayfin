import Toybox.Activity;
import Toybox.ActivityRecording;
import Toybox.Lang;
import Toybox.SensorLogging;
import Toybox.System;

// What the recorder asks of a session; a test gives its own.
typedef RecordingSession as interface {
    function start() as Boolean;
    function stop() as Boolean;
    function save() as Boolean;
    function discard() as Boolean;
    function isRecording() as Boolean;
};

// One activity recording with the raw accelerometer and gyroscope samples in its FIT file.
class Recorder {
    private var mSession as RecordingSession?;
    private var mStarted as Number = 0;
    // Milliseconds recorded before the last start.
    private var mBefore as Number = 0;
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
        return isRecording() ? (mBefore + System.getTimer() - mStarted) / 1000 : 0;
    }

    function start() as Void {
        if (mSession != null) {
            return;
        }
        var logger = new SensorLogging.SensorLogger({
            :accelerometer => {:enabled => true},
            :gyroscope => {:enabled => true}
        });
        hold(ActivityRecording.createSession({
            :name => "Sailing",
            :sport => Activity.SPORT_SAILING,
            :sensorLogger => logger
        }));
    }

    // Starts this session and keeps it. Its time counts while it runs.
    function hold(session as RecordingSession) as Void {
        mFailed = !session.start();
        if (!mFailed) {
            mSession = session;
            mBefore = 0;
            mStarted = System.getTimer();
        }
    }

    function stop() as Void {
        var session = mSession;
        if (session != null && session.isRecording()) {
            mBefore += System.getTimer() - mStarted;
            session.stop();
        }
    }

    function resume() as Void {
        var session = mSession;
        if (session != null && !session.isRecording()) {
            mFailed = !session.start();
            mStarted = System.getTimer();
        }
    }

    function save() as Void {
        var session = mSession;
        if (session == null) {
            return;
        }
        if (session.isRecording()) {
            session.stop();
        }
        mFailed = !session.save();
        // A session that would not save is kept, to try again.
        if (!mFailed) {
            mSession = null;
        }
    }

    function discard() as Void {
        var session = mSession;
        if (session != null) {
            mFailed = !session.discard();
            mSession = null;
        }
    }
}
