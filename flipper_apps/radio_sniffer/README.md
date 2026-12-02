# Radio sniffer

Listen to all radio packets on a selected channel with configurable
modulation parameters and print them with metadata (RSSI, SNR, frequency
error, CRC status).

## Usage

```sh
pip install protobuf pyserial

# LoRa, 868.3 MHz, SF9/BW125kHz/CR4/5
./sniffer.py --freq 868.3M --sf 9 --bw 125k --cr 5

# GFSK, 433.92 MHz, 19.2 kbit/s
./sniffer.py --freq 433.92M --modulation fsk --bitrate 19200 --dev 4800 --rxbw 29.3k

# stop after 10 packets
./sniffer.py --freq 868.3M --count 10
```

The RPC serial port is autodetected by the USB interface string
("Radio Modem RPC"); use `--port /dev/ttyACM0` to select it manually.

The sniffer prints the transmit window the device reports (`DeviceInfo`) and
refuses a frequency or power outside it. A firmware that reports no window is
left unchecked.

Run `./sniffer.py --help` for the full parameter list. Frequencies and
bandwidths accept plain numbers in Hz or a `k`/`M`/`G` suffix.

## Output

```
[    0.512] #3     12B rssi= -60.5dBm snr= 8.25dB ferr=  -120Hz crc=ok | 01 02 03 04 | ....
```

- `#N` - running sequence number from the device
- `crc=BAD` packets are shown too (payload may be corrupted)
