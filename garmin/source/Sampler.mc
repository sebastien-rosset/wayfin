import Toybox.Lang;
import Toybox.Sensor;
import Toybox.System;
import Toybox.Time;

// Takes the accelerometer and gyroscope, a second at a time, and makes a record of each half.
class Sampler {
    private const RATE = 25;

    private var mLink as Link;
    private var mWatch as Number;
    private var mSequence as Number;
    // UTC in milliseconds is this plus the system's timer. The watch's clock gives whole seconds,
    // so it is up to a second early, which `engine wrist` searches for with its clock shift.
    private var mClock as Long;

    private var mHelm as Helm;

    function initialize(link as Link, helm as Helm) {
        mLink = link;
        mHelm = helm;
        var id = System.getDeviceSettings().uniqueIdentifier;
        mWatch = id == null ? 0 : id.hashCode() & 0xff;
        var now = Time.now().value();
        // From the time, so that an app started again does not repeat its numbers.
        mSequence = (now % 32768) * 2;
        mClock = now.toLong() * 1000 - System.getTimer();
    }

    function start() as Void {
        Sensor.registerSensorDataListener(method(:onData), {
            :period => 1,
            :accelerometer => {:enabled => true, :sampleRate => RATE},
            :gyroscope => {:enabled => true, :sampleRate => RATE}
        });
    }

    function stop() as Void {
        Sensor.unregisterSensorDataListener();
    }

    function onData(data as Sensor.SensorData) as Void {
        var acceleration = data.accelerometerData;
        var turning = data.gyroscopeData;
        if (acceleration != null && turning != null) {
            var count = acceleration.x.size() < turning.x.size()
                ? acceleration.x.size() : turning.x.size();
            // The samples end now.
            var start = mClock + System.getTimer() - 1000;
            var half = count / 2;
            if (half > 0) {
                add(acceleration, turning, 0, half, start);
                add(acceleration, turning, half, count, start + 500);
            }
        }
        mLink.tick();
    }

    private function add(acceleration as Sensor.AccelerometerData, turning as Sensor.GyroscopeData,
            from as Number, to as Number, start as Long) as Void {
        var means = [
            meanOfTwoBytes(acceleration.x, from, to, 1),
            meanOfTwoBytes(acceleration.y, from, to, 1),
            meanOfTwoBytes(acceleration.z, from, to, 1),
            meanOfTwoBytes(turning.x, from, to, 10),
            meanOfTwoBytes(turning.y, from, to, 10),
            meanOfTwoBytes(turning.z, from, to, 10)
        ] as Array<Number>;
        mLink.add(encodeRecord(mWatch, mSequence, (start / 1000).toNumber(),
            markedTenth(((start % 1000) / 100).toNumber(), mHelm.state), means));
        mSequence = (mSequence + 1) & 0xffff;
    }
}
