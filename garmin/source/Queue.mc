import Toybox.Lang;

// The records that the boat has not confirmed, oldest first, in one block of memory. Their
// sequence numbers follow each other.
class Queue {
    private var mBytes as ByteArray;
    private var mCapacity as Number;
    private var mHead as Number = 0;
    private var mCount as Number = 0;
    // How many of them have been sent in this pass.
    private var mSent as Number = 0;

    function initialize(capacity as Number) {
        mCapacity = capacity;
        mBytes = new [capacity * RECORD_LENGTH]b;
    }

    function size() as Number {
        return mCount;
    }

    // The oldest is dropped when there is no room.
    function add(record as ByteArray) as Void {
        if (mCount == mCapacity) {
            drop(1);
        }
        var at = ((mHead + mCount) % mCapacity) * RECORD_LENGTH;
        for (var i = 0; i < RECORD_LENGTH; i++) {
            mBytes[at + i] = record[i];
        }
        mCount++;
    }

    // The next record to send, marked when it is the oldest kept; null when all have been sent.
    function next() as ByteArray? {
        if (mSent >= mCount) {
            return null;
        }
        var at = ((mHead + mSent) % mCapacity) * RECORD_LENGTH;
        var record = mBytes.slice(at, at + RECORD_LENGTH);
        if (mSent == 0) {
            record[7] = record[7] | 0x80;
        }
        mSent++;
        return record;
    }

    // Sends from the oldest again.
    function rewind() as Void {
        mSent = 0;
    }

    function sent() as Number {
        return mSent;
    }

    // Drops what the boat has, up to this sequence number. Gives how many that was: none for a
    // number that is not one of these.
    function confirm(sequence as Number) as Number {
        if (mCount == 0) {
            return 0;
        }
        var at = mHead * RECORD_LENGTH;
        var oldest = mBytes[at + 1] + mBytes[at + 2] * 256;
        var through = ((sequence - oldest) & 0xffff) + 1;
        if (through > mCount) {
            return 0;
        }
        drop(through);
        return through;
    }

    private function drop(count as Number) as Void {
        mHead = (mHead + count) % mCapacity;
        mCount -= count;
        mSent = mSent > count ? mSent - count : 0;
    }
}
