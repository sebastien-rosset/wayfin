import Toybox.BluetoothLowEnergy;
import Toybox.Lang;
import Toybox.System;
import Toybox.WatchUi;

// The watch's side of SPEC-0232: finds the boat's computer, writes the records without a
// response, and drops each once the computer has confirmed it.
class Link extends BluetoothLowEnergy.BleDelegate {
    // Ten minutes of records, two a second.
    private const KEPT = 1200;
    // How long without a confirmation before what is unconfirmed is sent again.
    private const PATIENCE = 2000;
    // How long a connection may take to be ready, and a write to be taken.
    private const CONNECTING = 10000;
    private const WRITING = 3000;

    private var mService as BluetoothLowEnergy.Uuid;
    private var mRecord as BluetoothLowEnergy.Uuid;
    private var mConfirm as BluetoothLowEnergy.Uuid;
    private var mDevice as BluetoothLowEnergy.Device?;
    private var mQueue as Queue = new Queue(KEPT);
    private var mState as String = "starting";
    // Whether records may be written, and whether one is on its way.
    private var mReady as Boolean = false;
    private var mBusy as Boolean = false;
    private var mProgress as Number = 0;
    // When the connection was begun, and when the last record was written.
    private var mBegun as Number = 0;
    private var mWritten as Number = 0;

    function initialize() {
        BleDelegate.initialize();
        mService = BluetoothLowEnergy.stringToUuid("0bbcbb14-90f9-4097-b989-4d7742c36cbf");
        mRecord = BluetoothLowEnergy.stringToUuid("2fd5e58f-c6f7-4a67-add1-79d215a51150");
        mConfirm = BluetoothLowEnergy.stringToUuid("d63fc13a-dabc-46e4-aa10-b972562ec43a");
    }

    function start() as Void {
        BluetoothLowEnergy.setDelegate(self);
        BluetoothLowEnergy.registerProfile({
            :uuid => mService,
            :characteristics => [
                {:uuid => mRecord},
                {:uuid => mConfirm, :descriptors => [BluetoothLowEnergy.cccdUuid()]}
            ]
        });
    }

    function state() as String {
        return mState;
    }

    function waiting() as Number {
        return mQueue.size();
    }

    function add(record as ByteArray) as Void {
        mQueue.add(record);
        send();
    }

    // Called every second.
    function tick() as Void {
        var device = mDevice;
        // A connection that does not become ready is given up, and the boat looked for again.
        if (device != null && !mReady && System.getTimer() - mBegun >= CONNECTING) {
            drop(device);
        }
        if (mBusy && System.getTimer() - mWritten >= WRITING) {
            mBusy = false;
        }
        if (mQueue.sent() > 0 && System.getTimer() - mProgress >= PATIENCE) {
            mQueue.rewind();
            mProgress = System.getTimer();
        }
        send();
    }

    function onProfileRegister(uuid as BluetoothLowEnergy.Uuid, status as BluetoothLowEnergy.Status) as Void {
        if (status == BluetoothLowEnergy.STATUS_SUCCESS) {
            scan();
        } else {
            mState = "profile refused";
        }
        WatchUi.requestUpdate();
    }

    private function scan() as Void {
        mState = "scanning";
        BluetoothLowEnergy.setScanState(BluetoothLowEnergy.SCAN_STATE_SCANNING);
    }

    function onScanResults(scanResults as BluetoothLowEnergy.Iterator) as Void {
        for (var result = scanResults.next(); result != null; result = scanResults.next()) {
            if (mDevice == null && offers(result as BluetoothLowEnergy.ScanResult)) {
                BluetoothLowEnergy.setScanState(BluetoothLowEnergy.SCAN_STATE_OFF);
                connect(result as BluetoothLowEnergy.ScanResult);
            }
        }
        WatchUi.requestUpdate();
    }

    private function connect(result as BluetoothLowEnergy.ScanResult) as Void {
        mState = "connecting";
        mBegun = System.getTimer();
        try {
            mDevice = BluetoothLowEnergy.pairDevice(result);
        } catch (e instanceof Lang.Exception) {
            mDevice = null;
        }
        if (mDevice == null) {
            scan();
        }
    }

    private function drop(device as BluetoothLowEnergy.Device) as Void {
        mReady = false;
        mBusy = false;
        mDevice = null;
        try {
            BluetoothLowEnergy.unpairDevice(device);
        } catch (e instanceof Lang.Exception) {
            // It is gone already.
        }
        scan();
    }

    private function offers(result as BluetoothLowEnergy.ScanResult) as Boolean {
        var uuids = result.getServiceUuids();
        for (var uuid = uuids.next(); uuid != null; uuid = uuids.next()) {
            if (mService.equals(uuid)) {
                return true;
            }
        }
        return false;
    }

    function onConnectedStateChanged(device as BluetoothLowEnergy.Device, state as BluetoothLowEnergy.ConnectionState) as Void {
        mReady = false;
        mBusy = false;
        if (state == BluetoothLowEnergy.CONNECTION_STATE_CONNECTED) {
            mDevice = device;
            mState = "connected";
            mBegun = System.getTimer();
            mQueue.rewind();
            subscribe();
        } else {
            drop(device);
        }
        WatchUi.requestUpdate();
    }

    // One request may be outstanding, so the records start once the computer has taken this.
    private function subscribe() as Void {
        var device = mDevice;
        var service = device == null ? null : device.getService(mService);
        var characteristic = service == null ? null : service.getCharacteristic(mConfirm);
        var descriptor = characteristic == null
            ? null : characteristic.getDescriptor(BluetoothLowEnergy.cccdUuid());
        if (descriptor == null) {
            mState = "not the boat";
            return;
        }
        try {
            descriptor.requestWrite([0x01, 0x00]b);
        } catch (e instanceof Lang.Exception) {
            mState = "no confirmations";
        }
    }

    function onDescriptorWrite(descriptor as BluetoothLowEnergy.Descriptor, status as BluetoothLowEnergy.Status) as Void {
        if (status == BluetoothLowEnergy.STATUS_SUCCESS) {
            mReady = true;
            mProgress = System.getTimer();
            send();
        } else {
            mState = "no confirmations";
        }
        WatchUi.requestUpdate();
    }

    // A confirmation: the watch's number, then the sequence number, little-endian. Another
    // watch's numbers are ignored.
    function onCharacteristicChanged(characteristic as BluetoothLowEnergy.Characteristic, value as ByteArray) as Void {
        var id = System.getDeviceSettings().uniqueIdentifier;
        if (value.size() >= 3 && value[0] == (id == null ? 0 : id.hashCode() & 0xff)) {
            if (mQueue.confirm(value[1] + value[2] * 256) > 0) {
                mProgress = System.getTimer();
            }
        }
    }

    private function send() as Void {
        var device = mDevice;
        if (!mReady || mBusy || device == null) {
            return;
        }
        var service = device.getService(mService);
        var characteristic = service == null ? null : service.getCharacteristic(mRecord);
        if (characteristic == null) {
            return;
        }
        var record = mQueue.next();
        if (record == null) {
            return;
        }
        try {
            characteristic.requestWrite(record, {:writeType => BluetoothLowEnergy.WRITE_TYPE_DEFAULT});
            mBusy = true;
            mWritten = System.getTimer();
        } catch (e instanceof Lang.Exception) {
            // It is sent again with the next pass.
        }
    }

    function onCharacteristicWrite(characteristic as BluetoothLowEnergy.Characteristic, status as BluetoothLowEnergy.Status) as Void {
        mBusy = false;
        // After a failure the next record or second tries again.
        if (status == BluetoothLowEnergy.STATUS_SUCCESS) {
            send();
        }
    }
}
