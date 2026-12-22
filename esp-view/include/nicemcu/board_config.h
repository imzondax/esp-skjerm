#ifndef NICEMCU_BOARD_CONFIG_H
#define NICEMCU_BOARD_CONFIG_H

#include <cstddef>
#include <cstdint>

namespace nicemcu {
namespace board {

// Landscape: the panel is natively 240x320 portrait, rotated 90 degrees clockwise in hardware.
constexpr uint16_t kDisplayWidth = 320;
constexpr uint16_t kDisplayHeight = 240;

constexpr int kDisplayMosi = 13;
constexpr int kDisplayClock = 14;
constexpr int kDisplayChipSelect = 15;
constexpr int kDisplayDataCommand = 12;
constexpr int kSharedReset = 2;
constexpr int kBacklight = 25;
constexpr uint32_t kDisplayClockHz = 40000000;  // pins 13/14/15 are HSPI IO_MUX pins, so 40 MHz is safe
constexpr std::size_t kDrawBufferPixels =
    static_cast<std::size_t>(kDisplayWidth) * kDisplayHeight / 10;  // 15 KB; leaves heap for HTTPS

constexpr int kTouchSda = 33;
constexpr int kTouchScl = 32;
constexpr int kTouchInterrupt = 36;
constexpr uint8_t kTouchAddress = 0x15;
constexpr uint32_t kTouchClockHz = 400000;

}  // namespace board
}  // namespace nicemcu

#endif  // NICEMCU_BOARD_CONFIG_H
