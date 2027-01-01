#pragma once

#include <algorithm>
#include <cmath>
#include <cstdint>
#include <functional>
#include <mutex>
#include <optional>
#include <string>
#include <string_view>
#include <unordered_map>
#include <utility>
#include <vector>

namespace gpui_gesture_handler {

constexpr int32_t kUndetermined = 0;
constexpr int32_t kFailed = 1;
constexpr int32_t kBegan = 2;
constexpr int32_t kCancelled = 3;
constexpr int32_t kActive = 4;
constexpr int32_t kEnd = 5;

struct GestureConfig {
  bool enabled{true};
  float minDist{3.0f};
  float minDurationMs{500.0f};
  float maxDurationMs{500.0f};
  float maxDist{10.0f};
};

struct GestureConfigPatch {
  std::optional<bool> enabled;
  std::optional<float> minDist;
  std::optional<float> minDurationMs;
  std::optional<float> maxDurationMs;
  std::optional<float> maxDist;
};

struct PointerEvent {
  std::vector<int32_t> targetChain;
  float x{0};
  float y{0};
  int32_t phase{0};
  double timestamp{0};
};

struct GesturePayload {
  int32_t handlerTag{0};
  int32_t state{kUndetermined};
  std::optional<int32_t> oldState;
  float x{0};
  float y{0};
  float absoluteX{0};
  float absoluteY{0};
  float translationX{0};
  float translationY{0};
  double velocityX{0};
  double velocityY{0};
  int32_t numberOfPointers{1};
  int32_t pointerType{2};
  double duration{0};
};

struct ViewGestureEvent {
  int32_t viewTag{-1};
  std::string eventType;
  GesturePayload payload;
};

struct DeviceGestureEvent {
  std::string eventName;
  GesturePayload payload;
};

struct RecognizedEvents {
  std::vector<ViewGestureEvent> viewEvents;
  std::vector<DeviceGestureEvent> deviceEvents;
};

class GestureEngine {
 public:
  struct Hooks {
    std::function<void(bool)> setFramesRequested;
    std::function<void(uint64_t)> reportPendingWork;
    std::function<bool()> isPendingWorkReportingEnabled;
  };

  explicit GestureEngine(Hooks hooks = {}) : hooks_(std::move(hooks)) {}

  void createHandler(
      int32_t handlerTag,
      std::string handlerName,
      GestureConfig config) {
    Handler handler;
    handler.name = std::move(handlerName);
    handler.config = config;
    std::lock_guard<std::mutex> lock(mutex_);
    handlers_.insert_or_assign(handlerTag, std::move(handler));
    syncPendingStateLocked(true);
  }

  bool attachHandler(int32_t handlerTag, int32_t viewTag, int32_t actionType) {
    std::lock_guard<std::mutex> lock(mutex_);
    auto found = handlers_.find(handlerTag);
    if (found == handlers_.end()) {
      return false;
    }
    found->second.viewTag = viewTag;
    found->second.actionType = actionType;
    return true;
  }

  void setConfig(int32_t handlerTag, GestureConfig config) {
    std::lock_guard<std::mutex> lock(mutex_);
    auto found = handlers_.find(handlerTag);
    if (found == handlers_.end()) {
      return;
    }
    found->second.config = config;
    if (!found->second.config.enabled) {
      found->second.pendingMove.reset();
      syncPendingStateLocked(true);
    }
  }

  void updateConfig(int32_t handlerTag, const GestureConfigPatch& patch) {
    std::lock_guard<std::mutex> lock(mutex_);
    auto found = handlers_.find(handlerTag);
    if (found == handlers_.end()) {
      return;
    }
    if (patch.enabled) found->second.config.enabled = *patch.enabled;
    if (patch.minDist) found->second.config.minDist = *patch.minDist;
    if (patch.minDurationMs)
      found->second.config.minDurationMs = *patch.minDurationMs;
    if (patch.maxDurationMs)
      found->second.config.maxDurationMs = *patch.maxDurationMs;
    if (patch.maxDist) found->second.config.maxDist = *patch.maxDist;
    if (!found->second.config.enabled) {
      found->second.pendingMove.reset();
      syncPendingStateLocked(true);
    }
  }

  bool configureRelations(
      int32_t handlerTag,
      std::vector<int32_t> simultaneousHandlers,
      std::vector<int32_t> waitFor,
      std::vector<int32_t> blocksHandlers) {
    std::lock_guard<std::mutex> lock(mutex_);
    auto found = handlers_.find(handlerTag);
    if (found == handlers_.end()) {
      return false;
    }
    found->second.simultaneousHandlers = std::move(simultaneousHandlers);
    found->second.waitFor = std::move(waitFor);
    found->second.blocksHandlers = std::move(blocksHandlers);
    return true;
  }

  void dropHandler(int32_t handlerTag) {
    std::lock_guard<std::mutex> lock(mutex_);
    handlers_.erase(handlerTag);
    syncPendingStateLocked(true);
  }

  RecognizedEvents processPointer(const PointerEvent& pointer) {
    RecognizedEvents events;
    std::lock_guard<std::mutex> lock(mutex_);
    if (pointer.phase == 0) {
      for (auto& [handlerTag, handler] : handlers_) {
        if (!handler.config.enabled || handler.viewTag < 0 ||
            std::find(
                pointer.targetChain.begin(),
                pointer.targetChain.end(),
                handler.viewTag) == pointer.targetChain.end()) {
          continue;
        }
        handler.state = kUndetermined;
        handler.startX = pointer.x;
        handler.startY = pointer.y;
        handler.lastX = pointer.x;
        handler.lastY = pointer.y;
        handler.startTime = pointer.timestamp;
        handler.lastTime = pointer.timestamp;
        handler.recognized = false;
        handler.pendingMove.reset();
        appendState(events, handlerTag, handler, kBegan, pointer);
      }
      syncPendingStateLocked(true);
      return events;
    }

    if (pointer.phase == 2) {
      // Resolve recognizers that cannot succeed on release before testing tap
      // handlers that may be waiting for them to fail.
      for (auto& [handlerTag, handler] : handlers_) {
        if (handler.state != kBegan || isTap(handler)) {
          continue;
        }
        const float dx = pointer.x - handler.startX;
        const float dy = pointer.y - handler.startY;
        if (isLongPress(handler)) {
          const auto elapsed = pointer.timestamp - handler.startTime;
          if (elapsed >= handler.config.minDurationMs &&
              std::hypot(dx, dy) <= handler.config.maxDist &&
              !hasRecognizedWaitForLocked(handler) &&
              !blockedByActiveHandlerLocked(handlerTag)) {
            appendState(events, handlerTag, handler, kActive, pointer);
          } else {
            appendState(events, handlerTag, handler, kFailed, pointer);
          }
        } else {
          appendState(events, handlerTag, handler, kFailed, pointer);
        }
      }
    }

    for (auto& [handlerTag, handler] : handlers_) {
      if (handler.state != kBegan && handler.state != kActive) {
        continue;
      }
      if (pointer.phase == 4) {
        if (handler.state == kActive && isPan(handler) &&
            handler.pendingMove.has_value()) {
          const auto move = *handler.pendingMove;
          handler.pendingMove.reset();
          appendEvent(
              events,
              handler,
              "topGestureHandlerEvent",
              payloadFor(
                  handlerTag, handler, handler.state, kUndetermined, move, false));
          continue;
        }
        const float dx = pointer.x - handler.startX;
        const float dy = pointer.y - handler.startY;
        const auto elapsed = pointer.timestamp - handler.startTime;
        if (handler.state == kBegan && isLongPress(handler) &&
            elapsed >= handler.config.minDurationMs &&
            std::hypot(dx, dy) <= handler.config.maxDist) {
          if (hasRecognizedWaitForLocked(handler) ||
              blockedByActiveHandlerLocked(handlerTag)) {
            appendState(events, handlerTag, handler, kFailed, pointer);
          } else if (!hasUnresolvedWaitForLocked(handler)) {
            appendState(events, handlerTag, handler, kActive, pointer);
          }
        }
      } else if (pointer.phase == 1) {
        const float dx = pointer.x - handler.startX;
        const float dy = pointer.y - handler.startY;
        if (handler.state == kBegan && isPan(handler) &&
            std::hypot(dx, dy) >= handler.config.minDist) {
          if (hasRecognizedWaitForLocked(handler) ||
              blockedByActiveHandlerLocked(handlerTag)) {
            appendState(events, handlerTag, handler, kFailed, pointer);
          } else if (!hasUnresolvedWaitForLocked(handler)) {
            appendState(events, handlerTag, handler, kActive, pointer);
          }
        } else if (
            handler.state == kBegan && isLongPress(handler) &&
            pointer.timestamp - handler.startTime >=
                handler.config.minDurationMs &&
            std::hypot(dx, dy) <= handler.config.maxDist) {
          if (hasRecognizedWaitForLocked(handler) ||
              blockedByActiveHandlerLocked(handlerTag)) {
            appendState(events, handlerTag, handler, kFailed, pointer);
          } else if (!hasUnresolvedWaitForLocked(handler)) {
            appendState(events, handlerTag, handler, kActive, pointer);
          }
        }
        if (handler.state == kActive) {
          if (isPan(handler)) {
            handler.pendingMove = pointer;
          } else if (isLongPress(handler)) {
            appendEvent(
                events,
                handler,
                "topGestureHandlerEvent",
                payloadFor(
                    handlerTag,
                    handler,
                    handler.state,
                    kUndetermined,
                    pointer,
                    false));
          }
        }
      } else if (pointer.phase == 2) {
        const float dx = pointer.x - handler.startX;
        const float dy = pointer.y - handler.startY;
        if (isTap(handler) && handler.state == kBegan &&
            pointer.timestamp - handler.startTime <=
                handler.config.maxDurationMs &&
            std::hypot(dx, dy) <= handler.config.maxDist) {
          if (hasRecognizedWaitForLocked(handler) ||
              blockedByActiveHandlerLocked(handlerTag)) {
            appendState(events, handlerTag, handler, kFailed, pointer);
          } else if (!hasUnresolvedWaitForLocked(handler)) {
            appendState(events, handlerTag, handler, kActive, pointer);
          } else {
            appendState(events, handlerTag, handler, kFailed, pointer);
          }
        } else if (
            isLongPress(handler) && handler.state == kBegan &&
            pointer.timestamp - handler.startTime >=
                handler.config.minDurationMs &&
            std::hypot(dx, dy) <= handler.config.maxDist) {
          appendState(events, handlerTag, handler, kActive, pointer);
        } else if (handler.state == kBegan) {
          appendState(events, handlerTag, handler, kFailed, pointer);
        }
        if (handler.state == kActive) {
          if (isPan(handler) && handler.pendingMove.has_value()) {
            const auto move = *handler.pendingMove;
            handler.pendingMove.reset();
            appendEvent(
                events,
                handler,
                "topGestureHandlerEvent",
                payloadFor(
                    handlerTag,
                    handler,
                    handler.state,
                    kUndetermined,
                    move,
                    false));
          } else if (isTap(handler) || isLongPress(handler)) {
            appendEvent(
                events,
                handler,
                "topGestureHandlerEvent",
                payloadFor(
                    handlerTag,
                    handler,
                    handler.state,
                    kUndetermined,
                    pointer,
                    false));
          }
          appendState(events, handlerTag, handler, kEnd, pointer);
        }
        handler.pendingMove.reset();
        handler.lastX = pointer.x;
        handler.lastY = pointer.y;
        handler.lastTime = pointer.timestamp;
      } else if (pointer.phase == 3) {
        if (handler.state == kActive && isPan(handler) &&
            handler.pendingMove.has_value()) {
          const auto move = *handler.pendingMove;
          handler.pendingMove.reset();
          appendEvent(
              events,
              handler,
              "topGestureHandlerEvent",
              payloadFor(
                  handlerTag, handler, handler.state, kUndetermined, move, false));
        }
        handler.pendingMove.reset();
        appendState(
            events,
            handlerTag,
            handler,
            handler.state == kActive ? kCancelled : kFailed,
            pointer);
      }
    }

    // Keep gesture-handler frame demand active until onFrame() runs after the
    // returned view events have been dispatched to Reanimated, avoiding a
    // true -> false -> true dip on active drag frames or terminal flushes.
    syncPendingStateLocked(false);
    return events;
  }

  void onFrame() {
    std::lock_guard<std::mutex> lock(mutex_);
    syncPendingStateLocked(true);
  }

  void clearPendingMoves() {
    std::lock_guard<std::mutex> lock(mutex_);
    for (auto& [_, handler] : handlers_) {
      handler.pendingMove.reset();
    }
    lastReportedPendingWork_ = 0;
    if (hooks_.reportPendingWork) {
      hooks_.reportPendingWork(0);
    }
    framesRequested_ = false;
    if (hooks_.setFramesRequested) {
      hooks_.setFramesRequested(false);
    }
  }

 private:
  struct Handler {
    std::string name;
    GestureConfig config;
    int32_t viewTag{-1};
    int32_t actionType{0};
    int32_t state{kUndetermined};
    float startX{0};
    float startY{0};
    float lastX{0};
    float lastY{0};
    double startTime{0};
    double lastTime{0};
    bool recognized{false};
    std::optional<PointerEvent> pendingMove;
    std::vector<int32_t> simultaneousHandlers;
    std::vector<int32_t> waitFor;
    std::vector<int32_t> blocksHandlers;
  };

  static bool runsOnJS(const Handler& handler) {
    constexpr int32_t kJSFunctionOldAPI = 3;
    constexpr int32_t kJSFunctionNewAPI = 4;
    return handler.actionType == kJSFunctionOldAPI ||
        handler.actionType == kJSFunctionNewAPI;
  }

  static bool isPan(const Handler& handler) {
    return handler.name == "Pan" || handler.name == "PanGestureHandler";
  }

  static bool isTap(const Handler& handler) {
    return handler.name == "Tap" || handler.name == "TapGestureHandler";
  }

  static bool isLongPress(const Handler& handler) {
    return handler.name == "LongPress" ||
        handler.name == "LongPressGestureHandler";
  }

  static bool hasTag(const std::vector<int32_t>& tags, int32_t tag) {
    return std::find(tags.begin(), tags.end(), tag) != tags.end();
  }

  static GesturePayload payloadFor(
      int32_t handlerTag,
      const Handler& handler,
      int32_t state,
      int32_t oldState,
      const PointerEvent& pointer,
      bool stateChange) {
    const float dx = pointer.x - handler.startX;
    const float dy = pointer.y - handler.startY;
    const double elapsed = std::max(1.0, pointer.timestamp - handler.lastTime);
    GesturePayload payload;
    payload.handlerTag = handlerTag;
    payload.state = state;
    if (stateChange) {
      payload.oldState = oldState;
    }
    payload.x = dx;
    payload.y = dy;
    payload.absoluteX = pointer.x;
    payload.absoluteY = pointer.y;
    payload.translationX = dx;
    payload.translationY = dy;
    payload.velocityX = (pointer.x - handler.lastX) * 1000.0 / elapsed;
    payload.velocityY = (pointer.y - handler.lastY) * 1000.0 / elapsed;
    payload.numberOfPointers = 1;
    payload.pointerType = 2;
    payload.duration = pointer.timestamp - handler.startTime;
    return payload;
  }

  static void appendEvent(
      RecognizedEvents& events,
      const Handler& handler,
      const char* type,
      const GesturePayload& payload) {
    if (runsOnJS(handler)) {
      const bool stateChange =
          std::string_view(type) == "topGestureHandlerStateChange";
      events.deviceEvents.push_back(
          {stateChange ? "onGestureHandlerStateChange"
                       : "onGestureHandlerEvent",
           payload});
      return;
    }
    events.viewEvents.push_back({handler.viewTag, type, payload});
  }

  static void appendState(
      RecognizedEvents& events,
      int32_t handlerTag,
      Handler& handler,
      int32_t nextState,
      const PointerEvent& pointer) {
    if (handler.state == nextState) {
      return;
    }
    const auto oldState = handler.state;
    handler.state = nextState;
    if (nextState == kActive) {
      handler.recognized = true;
    }
    appendEvent(
        events,
        handler,
        "topGestureHandlerStateChange",
        payloadFor(handlerTag, handler, nextState, oldState, pointer, true));
  }

  bool hasRecognizedWaitForLocked(const Handler& handler) const {
    for (const auto tag : handler.waitFor) {
      const auto dependency = handlers_.find(tag);
      if (dependency != handlers_.end() && dependency->second.recognized) {
        return true;
      }
    }
    return false;
  }

  bool hasUnresolvedWaitForLocked(const Handler& handler) const {
    for (const auto tag : handler.waitFor) {
      const auto dependency = handlers_.find(tag);
      if (dependency != handlers_.end() && dependency->second.state == kBegan &&
          !dependency->second.recognized) {
        return true;
      }
    }
    return false;
  }

  bool blockedByActiveHandlerLocked(int32_t handlerTag) const {
    for (const auto& [otherTag, other] : handlers_) {
      if (otherTag != handlerTag && other.state == kActive &&
          hasTag(other.blocksHandlers, handlerTag)) {
        return true;
      }
    }
    return false;
  }

  void syncPendingStateLocked(bool allowReleaseFrameDemand) {
    uint64_t pendingMoves = 0;
    for (const auto& [_, handler] : handlers_) {
      if (handler.pendingMove.has_value()) {
        ++pendingMoves;
      }
    }
    const bool reportEnabled = !hooks_.isPendingWorkReportingEnabled ||
        hooks_.isPendingWorkReportingEnabled();
    if (hooks_.reportPendingWork &&
        (reportEnabled || lastReportedPendingWork_ != 0)) {
      const uint64_t reported = reportEnabled ? pendingMoves : 0;
      if (reported != lastReportedPendingWork_) {
        lastReportedPendingWork_ = reported;
        hooks_.reportPendingWork(reported);
      }
    }
    if (pendingMoves > 0) {
      if (!framesRequested_) {
        framesRequested_ = true;
        if (hooks_.setFramesRequested) {
          hooks_.setFramesRequested(true);
        }
      }
    } else if (allowReleaseFrameDemand && framesRequested_) {
      framesRequested_ = false;
      if (hooks_.setFramesRequested) {
        hooks_.setFramesRequested(false);
      }
    }
  }

  Hooks hooks_;
  std::mutex mutex_;
  std::unordered_map<int32_t, Handler> handlers_;
  bool framesRequested_{false};
  uint64_t lastReportedPendingWork_{0};
};

} // namespace gpui_gesture_handler
