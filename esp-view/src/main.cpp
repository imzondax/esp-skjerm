// Thin client: shows JPEG frames from the PC program (../pc) and sends touches back.
// WiFi: PC -> ESP: u32 LE length, u16 x, u16 y, u16 scroll, u16 number, JPEG, or 0xFF0000nn = brightness nn. ESP -> PC: 5 bytes: kind, x u16 LE, y u16 LE.
// USB:  PC -> ESP: 0xA5 at the start of a line + the same header, u32 CRC-32, JPEG, or a text line.
//       ESP -> PC: text lines "!<kind> <x> <y> <sum>", each sent twice; other lines are log output.
// A JPEG comes without its first bytes, which are always the same: tables.bin.
#include <Arduino.h>
#include <ESPmDNS.h>
#include <JPEGDEC.h>
#include <Preferences.h>
#include <WiFi.h>
#include <Wire.h>
#include <driver/spi_master.h>
#include <esp32/rom/crc.h>
#include <esp_lcd_panel_io.h>
#include <esp_lcd_panel_ops.h>
#include <esp_lcd_panel_vendor.h>
#include <lwip/sockets.h>

#include <algorithm>

#include "nicemcu/board_config.h"

namespace board = nicemcu::board;

namespace {

enum Kind : uint8_t { kDrawn = 0, kDown = 1, kMove = 2, kUp = 3, kAlive = 4, kAgain = 5 };

constexpr uint16_t kVersion = 4;  // same as VERSION in pc/src/protocol.rs
constexpr uint16_t kPort = 7777;
constexpr uint32_t kBaud = 2000000;  // same as BAUD in pc/src/protocol.rs; the most the CH340C can do
constexpr uint32_t kMaxFrame = 60000;  // same as MAX_FRAME in pc/src/protocol.rs
constexpr size_t kBlockPixels = 2048;  // MAX_BUFFERED_PIXELS in JPEGDEC
constexpr int kBacklightChannel = 15;

extern const uint8_t splash_start[] asm("_binary_src_splash_jpg_start");
extern const uint8_t splash_end[] asm("_binary_src_splash_jpg_end");
extern const uint8_t tables_start[] asm("_binary_src_tables_bin_start");
extern const uint8_t tables_end[] asm("_binary_src_tables_bin_end");

esp_lcd_panel_handle_t panel;
esp_lcd_panel_io_handle_t panel_io;
SemaphoreHandle_t free_blocks;
DMA_ATTR uint16_t blocks[2][kBlockPixels];  // one is sent to the panel while the next is decoded
JPEGDEC jpeg;
WiFiServer server(kPort);
WiFiClient client;
String ssid, pass;
bool usb = false;  // the PC program is talking to us over USB
uint32_t usb_heard = 0;
uint32_t touch_gap = 0;  // longest time between two looks at the touch panel, for the log
uint32_t touch_errors = 0;  // failed readings with a finger on the screen, for the log

bool on_transfer_done(esp_lcd_panel_io_handle_t, esp_lcd_panel_io_event_data_t*, void*) {
  BaseType_t woken = pdFALSE;
  xSemaphoreGiveFromISR(free_blocks, &woken);
  return woken == pdTRUE;
}

// The picture being received. It is decoded while it arrives, so it is never in memory as a whole.
struct {
  bool (*read)(uint8_t*, size_t);
  uint32_t left, crc;
  bool broken;
} incoming;

void poll_touch();  // also called while receiving and drawing, or quick taps in that time are lost

int draw_block(JPEGDRAW* d) {
  poll_touch();
  if(incoming.broken) return 0;
  static int next = 0;
  const size_t pixels = d->iWidth * d->iHeight;
  if(pixels > kBlockPixels) return 0;
  xSemaphoreTake(free_blocks, portMAX_DELAY);
  memcpy(blocks[next], d->pPixels, pixels * 2);
  if(esp_lcd_panel_draw_bitmap(panel, d->x, d->y, d->x + d->iWidth, d->y + d->iHeight, blocks[next]) != ESP_OK) {
    xSemaphoreGive(free_blocks);
    return 0;
  }
  next ^= 1;
  return 1;
}

bool draw_opened_jpeg(int x = 0, int y = 0) {
  const bool size_ok = x + jpeg.getWidth() <= board::kDisplayWidth && y + jpeg.getHeight() <= board::kDisplayHeight;
  if(size_ok) jpeg.setPixelType(RGB565_BIG_ENDIAN);
  const bool ok = size_ok && jpeg.decode(x, y, 0);
  jpeg.close();
  return ok;
}

// Shows the picture memory from column x on, wrapping around. The PC slides a new page in with this:
// it draws a strip where the old page is about to leave, and then scrolls past it.
void scroll_to(uint16_t x) {
  static uint16_t now = 0;
  if(x == now || x >= board::kDisplayWidth) return;
  now = x;
  const uint8_t start[] = {static_cast<uint8_t>(x >> 8), static_cast<uint8_t>(x)};
  esp_lcd_panel_io_tx_param(panel_io, 0x37, start, sizeof start);  // VSCSAD; waits for the drawing to finish
}

void show_splash() {
  scroll_to(0);
  if(jpeg.openFLASH(const_cast<uint8_t*>(splash_start), splash_end - splash_start, draw_block)) draw_opened_jpeg();
}

// Based on the NiceMCU example (LICENSE-NiceMCU.txt), without LVGL.
void init_display() {
  pinMode(board::kSharedReset, OUTPUT);
  digitalWrite(board::kSharedReset, LOW);
  delay(20);
  digitalWrite(board::kSharedReset, HIGH);
  delay(50);

  free_blocks = xSemaphoreCreateCounting(2, 2);
  spi_bus_config_t bus = {};
  bus.mosi_io_num = board::kDisplayMosi;
  bus.miso_io_num = GPIO_NUM_NC;
  bus.sclk_io_num = board::kDisplayClock;
  bus.quadwp_io_num = GPIO_NUM_NC;
  bus.quadhd_io_num = GPIO_NUM_NC;
  bus.max_transfer_sz = board::kDisplayWidth * 16 * 2;  // one row of JPEG blocks
  ESP_ERROR_CHECK(spi_bus_initialize(SPI2_HOST, &bus, SPI_DMA_CH_AUTO));

  esp_lcd_panel_io_spi_config_t io_config = {};
  io_config.cs_gpio_num = board::kDisplayChipSelect;
  io_config.dc_gpio_num = board::kDisplayDataCommand;
  io_config.pclk_hz = board::kDisplayClockHz;
  io_config.trans_queue_depth = 10;
  io_config.on_color_trans_done = on_transfer_done;
  io_config.lcd_cmd_bits = 8;
  io_config.lcd_param_bits = 8;
  ESP_ERROR_CHECK(esp_lcd_new_panel_io_spi(reinterpret_cast<esp_lcd_spi_bus_handle_t>(SPI2_HOST), &io_config, &panel_io));

  esp_lcd_panel_dev_config_t config = {};
  config.reset_gpio_num = GPIO_NUM_NC;
  config.color_space = ESP_LCD_COLOR_SPACE_RGB;
  config.bits_per_pixel = 16;
  ESP_ERROR_CHECK(esp_lcd_new_panel_st7789(panel_io, &config, &panel));
  ESP_ERROR_CHECK(esp_lcd_panel_init(panel));
  ESP_ERROR_CHECK(esp_lcd_panel_invert_color(panel, true));
  ESP_ERROR_CHECK(esp_lcd_panel_swap_xy(panel, true));
  ESP_ERROR_CHECK(esp_lcd_panel_mirror(panel, true, false));
  ESP_ERROR_CHECK(esp_lcd_panel_disp_on_off(panel, true));
}

// False on an I2C error (then `error` is set) or when nothing touches the screen.
bool read_touch(uint16_t& x, uint16_t& y, bool& error) {
  error = true;
  Wire.beginTransmission(board::kTouchAddress);
  Wire.write(0x02);
  if(Wire.endTransmission(false) != 0) return false;
  uint8_t p[5] = {};
  if(Wire.requestFrom(board::kTouchAddress, static_cast<uint8_t>(sizeof p)) != sizeof p) return false;
  error = false;
  for(uint8_t& b : p) b = Wire.read();
  if(p[0] == 0) return false;
  // Native portrait coordinates -> rotated landscape.
  const int px = (p[1] & 0x0F) << 8 | p[2], py = (p[3] & 0x0F) << 8 | p[4];
  x = std::min(py, board::kDisplayWidth - 1);
  y = board::kDisplayHeight - 1 - std::min(px, board::kDisplayHeight - 1);
  return true;
}

void send_wifi(Kind kind, uint16_t x = 0, uint16_t y = 0) {
  const uint8_t m[5] = {kind, static_cast<uint8_t>(x), static_cast<uint8_t>(x >> 8), static_cast<uint8_t>(y),
                        static_cast<uint8_t>(y >> 8)};
  if(!client.connected()) return;
  // client.write() waits 10 seconds on a dead link, and then neither touch nor USB works.
  const bool sent = send(client.fd(), m, sizeof m, MSG_DONTWAIT) == sizeof m;
  if(!sent && kind != kMove && kind != kAlive) client.stop();  // the PC connects again
}

void send_usb(Kind kind, uint16_t x = 0, uint16_t y = 0) {
  // The CH340C loses single characters when both sides send at once. A lost digit must not press another button,
  // and a lost line break must not join the two copies.
  char line[32];
  const int n = snprintf(line, sizeof line, "\n!%u %u %u %u\n", kind, x, y, kind + x + y);
  for(int i = 0; i < 2; ++i) Serial.write(reinterpret_cast<const uint8_t*>(line), n);
}

void send_touch(Kind kind, uint16_t x, uint16_t y) {
  usb ? send_usb(kind, x, y) : send_wifi(kind, x, y);
}

void poll_touch() {
  static uint32_t last_poll = 0;
  static bool down = false;
  static uint16_t x = 0, y = 0;
  if(millis() - last_poll < 15) return;
  touch_gap = std::max<uint32_t>(touch_gap, millis() - last_poll);
  last_poll = millis();

  static uint8_t errors = 0;  // in a row
  uint16_t nx, ny;
  bool error;
  const bool touched = read_touch(nx, ny, error);
  errors = error ? errors + 1 : 0;
  if(error && down) {
    ++touch_errors;
    if(errors < 3) return;  // one failed reading is not a lifted finger, or a held button is pressed twice
  }
  if(touched) {
    if(!down || nx != x || ny != y) send_touch(down ? kMove : kDown, nx, ny);
    down = true;
    x = nx;
    y = ny;
  } else if(down) {
    send_touch(kUp, x, y);
    down = false;
  }
}

bool read_wifi(uint8_t* out, size_t n) {
  uint32_t progress = millis();
  while(n > 0) {
    poll_touch();
    const int got = client.available() ? client.read(out, n) : 0;
    if(got > 0) {
      out += got;
      n -= got;
      progress = millis();
    } else if(!client.connected() || Serial.available() || millis() - progress > 5000) {
      return false;  // Serial: the PC has switched to USB, don't keep it waiting
    } else {
      delay(1);
    }
  }
  return true;
}

bool read_usb(uint8_t* out, size_t n) {
  uint32_t progress = millis();
  while(n > 0) {
    poll_touch();
    const size_t got = Serial.read(out, std::min<size_t>(n, Serial.available()));
    if(got > 0) {
      out += got;
      n -= got;
      progress = millis();
    } else if(millis() - progress > 100) {
      return false;
    } else {
      delay(1);
    }
  }
  return true;
}

struct __attribute__((packed)) Head {
  uint32_t size;
  uint16_t x, y, scroll, number;
};

void read_incoming(uint8_t* out, size_t n) {
  if(!incoming.broken && incoming.read(out, n)) {
    incoming.left -= n;
    incoming.crc = crc32_le(incoming.crc, out, n);
  } else {
    incoming.broken = true;
    memset(out, 0, n);
  }
}

int32_t read_jpeg(JPEGFILE* file, uint8_t* out, int32_t n) {
  n = std::min(n, file->iSize - file->iPos);
  const int32_t stored = constrain(tables_end - tables_start - file->iPos, 0, n);
  memcpy(out, tables_start + file->iPos, stored);
  if(n > stored) read_incoming(out + stored, n - stored);
  file->iPos += n;
  return n;
}

// JPEGDEC only seeks past long headers, which our pictures do not have.
int32_t seek_jpeg(JPEGFILE*, int32_t) {
  incoming.broken = true;
  return 0;
}

// False when the picture did not arrive whole.
bool draw_frame(const Head& h, bool (*read)(uint8_t*, size_t)) {
  const uint32_t start = millis();
  incoming = {read, h.size, crc32_le(0, reinterpret_cast<const uint8_t*>(&h), sizeof h), false};
  const bool ok = jpeg.open(nullptr, tables_end - tables_start + h.size, nullptr, read_jpeg, seek_jpeg, draw_block) && draw_opened_jpeg(h.x, h.y);
  uint8_t rest[256];
  while(incoming.left > 0 && !incoming.broken) read_incoming(rest, std::min<size_t>(incoming.left, sizeof rest));
  scroll_to(h.scroll);
  if(!ok) Serial.printf("[link] JPEG error %d\n", jpeg.getLastError());

  static uint32_t frames = 0, busy_ms = 0, last_log = 0;
  ++frames;
  busy_ms += millis() - start;
  if(millis() - last_log > 10000) {
    Serial.printf("[link] %.1f fps, receive and draw %u ms, last %u bytes, touch gap %u ms, touch errors %u, free heap %u, WiFi signal %d dBm\n", frames * 1000.0f / (millis() - last_log),
                  busy_ms / frames, h.size, touch_gap, touch_errors, ESP.getFreeHeap(), WiFi.RSSI());
    frames = busy_ms = touch_gap = touch_errors = 0;
    last_log = millis();
  }
  return !incoming.broken;
}

void receive_wifi_frame() {
  if(client.available() < 4) return;
  Head h = {};  // the ESP32 is little-endian, like the protocol
  const bool got_size = read_wifi(reinterpret_cast<uint8_t*>(&h.size), 4);
  const uint32_t size = h.size;
  if(got_size && size >> 8 == 0xFF0000) {
    ledcWrite(kBacklightChannel, size & 0xFF);
    return;
  }
  if(!got_size || size == 0 || size > kMaxFrame || !read_wifi(reinterpret_cast<uint8_t*>(&h.x), sizeof h - 4) || !draw_frame(h, read_wifi)) {
    Serial.printf("[link] bad frame (%u bytes), closing\n", size);
    client.stop();
    return;
  }
  send_wifi(kDrawn, h.number);
}

void receive_usb_frame() {
  static uint16_t expected = 0;  // a gap in the numbers means that a frame was lost; 0 starts over with a full picture
  Head h = {};
  uint32_t crc = 0;
  if(read_usb(reinterpret_cast<uint8_t*>(&h), sizeof h) && read_usb(reinterpret_cast<uint8_t*>(&crc), 4) && h.size > 0 &&
     h.size <= kMaxFrame && (h.number == 0 || h.number == expected) && draw_frame(h, read_usb) && incoming.crc == crc) {
    expected = h.number == UINT16_MAX ? 1 : h.number + 1;
    send_usb(kDrawn, h.number);
    return;
  }
  Serial.println("[link] bad USB frame");
  // The PC only has a few frames on the way without an answer, so they end in silence.
  for(uint32_t quiet = millis(); millis() - quiet < 20;) {
    if(Serial.read() >= 0) quiet = millis();
  }
  send_usb(kAgain, kVersion);
}

void keep_wifi() {
  static uint32_t last_try = millis();
  if(WiFi.status() == WL_CONNECTED || ssid.isEmpty() || millis() - last_try < 30000) return;
  last_try = millis();
  Serial.println("[wifi] not connected, retrying");
  WiFi.begin(ssid.c_str(), pass.c_str());
}

// Frames, "BRIGHT\t<0-255>\n", "WIFI\t<ssid>\t<password>\n" to save a login, and empty lines as a sign of life.
void read_usb_input() {
  static char line[128];  // "WIFI" + 32 + 63 characters and tabs fit
  static size_t n = 0;
  while(Serial.available()) {
    usb_heard = millis();
    const char c = Serial.read();
    if(n == 0 && c == '\xA5') {
      receive_usb_frame();
      continue;
    }
    if(c != '\n') {
      if(n < sizeof line - 1) line[n++] = c;
      continue;
    }
    if(!usb) {
      usb = true;
      Serial.println("[link] USB connected");
      send_usb(kAgain, kVersion);  // our screen may be showing something else
    }
    line[n] = 0;
    n = 0;
    if(strncmp(line, "BRIGHT\t", 7) == 0) ledcWrite(kBacklightChannel, constrain(atoi(line + 7), 0, 255));
    char* const name = strncmp(line, "WIFI\t", 5) == 0 ? line + 5 : nullptr;
    char* const tab = name ? strchr(name, '\t') : nullptr;
    if(!tab || tab == name) continue;
    *tab = 0;
    ssid = name;
    pass = tab + 1;
    Preferences prefs;
    const bool ok = prefs.begin("settings") && prefs.putString("ssid", ssid) == ssid.length() &&
                    prefs.putString("pass", pass) == pass.length();
    Serial.println(ok ? "[setup] saved" : "[setup] failed");
    WiFi.disconnect();
    WiFi.begin(ssid.c_str(), pass.c_str());
  }
}

}  // namespace

void setup() {
  Serial.setRxBufferSize(32768);  // room for the frames the PC may have on the way: Flow in pc/src/protocol.rs
  Serial.begin(kBaud);
  Serial.setRxFIFOFull(48);  // default 120 of 128 bytes: overflows at this speed when WiFi is busy
  init_display();
  Wire.begin(board::kTouchSda, board::kTouchScl, board::kTouchClockHz);
  show_splash();
  ledcSetup(kBacklightChannel, 400, 8);
  ledcAttachPin(board::kBacklight, kBacklightChannel);
  ledcWrite(kBacklightChannel, 128);

  Preferences prefs;  // written by read_usb_input() above
  prefs.begin("settings", true);
  ssid = prefs.getString("ssid", "");
  pass = prefs.getString("pass", "");
  prefs.end();
  if(ssid.isEmpty()) Serial.println("[wifi] no saved network: set it from the PC program");
  WiFi.onEvent([](arduino_event_id_t, arduino_event_info_t) {
    Serial.printf("[wifi] up, %s:%u\n", WiFi.localIP().toString().c_str(), kPort);
  }, ARDUINO_EVENT_WIFI_STA_GOT_IP);
  WiFi.mode(WIFI_STA);
  WiFi.setSleep(false);  // with modem sleep this board goes deaf on the LAN
  if(ssid.length()) WiFi.begin(ssid.c_str(), pass.c_str());
  MDNS.begin("esp-skjerm");
  server.begin();
}

void loop() {
  static bool linked = false;
  static uint32_t last_alive = 0;

  read_usb_input();
  keep_wifi();
  if(server.hasClient()) {  // a new connection replaces a dead one
    client = server.available();
    client.setNoDelay(true);
    linked = true;
    send_wifi(kAlive, kVersion);
    Serial.println("[link] WiFi connected");
  }
  if(client.connected()) receive_wifi_frame();
  if(linked && !client.connected()) {
    linked = false;
    Serial.println("[link] WiFi gone");
    if(!usb) show_splash();
  }
  if(usb && millis() - usb_heard > 3000) {
    usb = false;
    Serial.println("[link] USB gone");
    if(!linked) show_splash();
  }
  if(millis() - last_alive > 1000) {
    last_alive = millis();
    send_wifi(kAlive, kVersion);
    if(usb) send_usb(kAlive, kVersion);
  }
  poll_touch();
  delay(1);
}
