#include "GPUIGestureEngine.h"
#include "GpuiHost.h"
#include "GpuiModules.h"

#include <GPUIGestureHandlerSpec.h>
#include <ReactCommon/TurboModule.h>
#include <folly/dynamic.h>
#include <folly/json.h>
#include <glog/logging.h>
#include <jsi/JSIDynamic.h>

#include <cstdlib>
#include <memory>
#include <mutex>
#include <optional>
#include <string>
#include <utility>
#include <vector>

namespace {
using facebook::jsi::Runtime;
using facebook::react::TurboModule;
using gpui_gesture_handler::GestureConfig;
using gpui_gesture_handler::GestureConfigPatch;
using gpui_gesture_handler::GestureEngine;
using gpui_gesture_handler::GesturePayload;
using gpui_gesture_handler::PointerEvent;
using rngpui::extension::RawPointerEvent;
using rngpui::extension::RecognizedGesture;

bool gestureTracingEnabled() {
  static const bool enabled = std::getenv("RN_GPUI_DEBUG_GESTURES") != nullptr;
  return enabled;
}

bool testDriverEnabled() {
  static const bool enabled = std::getenv("RN_GPUI_TEST_DRIVER") != nullptr;
  return enabled;
}

std::optional<float> optionalNumber(
    const folly::dynamic& object,
    const char* key,
    std::optional<float> nullDefault = std::nullopt) {
  if (!object.isObject()) {
    return std::nullopt;
  }
  const auto* value = object.get_ptr(key);
  if (value == nullptr) {
    return std::nullopt;
  }
  if (value->isNumber()) {
    return static_cast<float>(value->asDouble());
  }
  if (value->isNull()) {
    return nullDefault;
  }
  return std::nullopt;
}

std::optional<bool> optionalBool(
    const folly::dynamic& object,
    const char* key,
    std::optional<bool> nullDefault = std::nullopt) {
  if (!object.isObject()) {
    return std::nullopt;
  }
  const auto* value = object.get_ptr(key);
  if (value == nullptr) {
    return std::nullopt;
  }
  if (value->isBool()) {
    return value->asBool();
  }
  if (value->isNull()) {
    return nullDefault;
  }
  return std::nullopt;
}

GestureConfig parseConfig(const folly::dynamic& config) {
  GestureConfig parsed;
  if (const auto enabled = optionalBool(config, "enabled")) {
    parsed.enabled = *enabled;
  }
  if (const auto minDist = optionalNumber(config, "minDist")) {
    parsed.minDist = *minDist;
  }
  if (const auto minDurationMs = optionalNumber(config, "minDurationMs")) {
    parsed.minDurationMs = *minDurationMs;
  }
  if (const auto maxDurationMs = optionalNumber(config, "maxDurationMs")) {
    parsed.maxDurationMs = *maxDurationMs;
  }
  if (const auto maxDist = optionalNumber(config, "maxDist")) {
    parsed.maxDist = *maxDist;
  }
  return parsed;
}

GestureConfigPatch parseConfigPatch(const folly::dynamic& config) {
  const GestureConfig defaults;
  GestureConfigPatch patch;
  patch.enabled = optionalBool(config, "enabled", defaults.enabled);
  patch.minDist = optionalNumber(config, "minDist", defaults.minDist);
  patch.minDurationMs =
      optionalNumber(config, "minDurationMs", defaults.minDurationMs);
  patch.maxDurationMs =
      optionalNumber(config, "maxDurationMs", defaults.maxDurationMs);
  patch.maxDist = optionalNumber(config, "maxDist", defaults.maxDist);
  return patch;
}

std::vector<int32_t> relationTags(
    const folly::dynamic& relations,
    const char* key) {
  std::vector<int32_t> tags;
  if (!relations.isObject()) {
    return tags;
  }
  const auto* values = relations.get_ptr(key);
  if (values == nullptr || !values->isArray()) {
    return tags;
  }
  tags.reserve(values->size());
  for (const auto& value : *values) {
    if (value.isInt()) {
      tags.push_back(static_cast<int32_t>(value.asInt()));
    }
  }
  return tags;
}

folly::dynamic payloadToDynamic(const GesturePayload& payload) {
  folly::dynamic object = folly::dynamic::object(
      "handlerTag", payload.handlerTag)("state", payload.state)("x", payload.x)(
      "y", payload.y)("absoluteX", payload.absoluteX)(
      "absoluteY", payload.absoluteY)("translationX", payload.translationX)(
      "translationY", payload.translationY)("velocityX", payload.velocityX)(
      "velocityY", payload.velocityY)(
      "numberOfPointers", payload.numberOfPointers)(
      "pointerType", payload.pointerType)("duration", payload.duration);
  if (payload.oldState.has_value()) {
    object["oldState"] = *payload.oldState;
  }
  return object;
}

GestureEngine& gestureEngine() {
  static GestureEngine engine(GestureEngine::Hooks{
      .setFramesRequested =
          [](bool needed) {
            rngpui::requestFrames("gesture-handler", needed);
          },
      .reportPendingWork =
          [](uint64_t count) {
            rngpui::reportPendingWork("gesture-handler", count);
          },
      .isPendingWorkReportingEnabled = []() { return testDriverEnabled(); },
  });
  return engine;
}

class GPUIGestureHandlerModule final
    : public facebook::react::NativeRNGestureHandlerModuleSpec<
          GPUIGestureHandlerModule> {
 public:
  explicit GPUIGestureHandlerModule(
      std::shared_ptr<facebook::react::CallInvoker> jsInvoker)
      : NativeRNGestureHandlerModuleSpec(std::move(jsInvoker)) {}

  ~GPUIGestureHandlerModule() override;

  // The JS side queues operations and flushes them in order, so every method
  // has to observe the same order the JS thread produced.
  static constexpr rngpui::ModuleThread kThread = rngpui::ModuleThread::JS;

  void createGestureHandler(
      Runtime&,
      std::string handlerName,
      double handlerTag,
      folly::dynamic config) {
    gestureEngine().createHandler(
        static_cast<int32_t>(handlerTag),
        std::move(handlerName),
        parseConfig(config));
  }

  void attachGestureHandler(
      Runtime&,
      double handlerTag,
      double viewTag,
      double actionType) {
    const auto tag = static_cast<int32_t>(handlerTag);
    const auto view = static_cast<int32_t>(viewTag);
    const auto action = static_cast<int32_t>(actionType);
    if (gestureEngine().attachHandler(tag, view, action) &&
        gestureTracingEnabled()) {
      LOG(INFO) << "[gesture-handler] attached handler=" << tag
                << " view=" << view << " action=" << action;
    }
  }

  void setGestureHandlerConfig(
      Runtime&,
      double handlerTag,
      folly::dynamic newConfig) {
    gestureEngine().setConfig(
        static_cast<int32_t>(handlerTag), parseConfig(newConfig));
  }

  void updateGestureHandlerConfig(
      Runtime&,
      double handlerTag,
      folly::dynamic newConfig) {
    if (!newConfig.isObject()) {
      return;
    }
    gestureEngine().updateConfig(
        static_cast<int32_t>(handlerTag), parseConfigPatch(newConfig));
  }

  void
  configureRelations(Runtime&, double handlerTag, folly::dynamic relations) {
    const auto tag = static_cast<int32_t>(handlerTag);
    auto simultaneous = relationTags(relations, "simultaneousHandlers");
    auto waitFor = relationTags(relations, "waitFor");
    auto blocks = relationTags(relations, "blocksHandlers");
    if (gestureTracingEnabled()) {
      auto formatTags = [](const std::vector<int32_t>& tags) {
        std::string result;
        for (const auto value : tags) {
          if (!result.empty())
            result += ",";
          result += std::to_string(value);
        }
        return result;
      };
      LOG(INFO) << "[gesture-handler] relations handler=" << tag
                << " simultaneous=" << formatTags(simultaneous)
                << " waitFor=" << formatTags(waitFor)
                << " blocks=" << formatTags(blocks);
    }
    gestureEngine().configureRelations(
        tag, std::move(simultaneous), std::move(waitFor), std::move(blocks));
  }

  void dropGestureHandler(Runtime&, double handlerTag) {
    gestureEngine().dropHandler(static_cast<int32_t>(handlerTag));
  }

  void flushOperations(Runtime&) {}

  bool installUIRuntimeBindings(Runtime&) {
    return true;
  }

  void emit(const std::string& name, folly::dynamic payload) {
    emitDeviceEvent(
        name,
        [payload = std::move(payload)](
            Runtime& runtime, std::vector<facebook::jsi::Value>& args) {
          args.emplace_back(facebook::jsi::valueFromDynamic(runtime, payload));
        });
  }
};

std::mutex currentModuleMutex;
std::weak_ptr<GPUIGestureHandlerModule> currentModule;
std::once_flag hooksRegistered;

GPUIGestureHandlerModule::~GPUIGestureHandlerModule() {
  std::lock_guard<std::mutex> lock(currentModuleMutex);
  if (currentModule.expired()) {
    gestureEngine().clearPendingMoves();
  }
}

} // namespace

std::shared_ptr<facebook::react::TurboModule>
create_gpui_gesture_handler_module(
    const std::string& name,
    std::shared_ptr<facebook::react::CallInvoker> jsInvoker) {
  if (name != GPUIGestureHandlerModule::kModuleName) {
    return nullptr;
  }
  std::call_once(hooksRegistered, [] {
    rngpui::registerPointerObserver([](const RawPointerEvent& pointer) {
      if (gestureTracingEnabled() && pointer.phase != 4) {
        LOG(INFO) << "[gesture-handler] pointer phase=" << pointer.phase
                  << " at (" << pointer.x << ',' << pointer.y
                  << ") chain=" << pointer.targetChain.size() << " tags";
      }
      PointerEvent event;
      event.targetChain = pointer.targetChain;
      event.x = pointer.x;
      event.y = pointer.y;
      event.phase = pointer.phase;
      event.timestamp = pointer.timestamp;

      auto recognized = gestureEngine().processPointer(event);
      std::shared_ptr<GPUIGestureHandlerModule> module;
      {
        std::lock_guard<std::mutex> lock(currentModuleMutex);
        module = currentModule.lock();
      }
      if (module) {
        for (const auto& deviceEvent : recognized.deviceEvents) {
          module->emit(
              deviceEvent.eventName, payloadToDynamic(deviceEvent.payload));
        }
      }
      std::vector<RecognizedGesture> viewEvents;
      viewEvents.reserve(recognized.viewEvents.size());
      for (const auto& viewEvent : recognized.viewEvents) {
        viewEvents.push_back(
            {viewEvent.viewTag,
             viewEvent.eventType,
             folly::toJson(payloadToDynamic(viewEvent.payload))});
      }
      if (gestureTracingEnabled() &&
          (pointer.phase != 4 || !viewEvents.empty() ||
           !recognized.deviceEvents.empty())) {
        LOG(INFO) << "[gesture-handler] recognized events="
                  << viewEvents.size() + recognized.deviceEvents.size();
      }
      return viewEvents;
    });
    rngpui::registerFrameCallback(
        [](double) { gestureEngine().onFrame(); });
    if (gestureTracingEnabled()) {
      LOG(INFO) << "[gesture-handler] native pointer processor installed";
    }
  });
  auto module =
      std::make_shared<GPUIGestureHandlerModule>(std::move(jsInvoker));
  {
    std::lock_guard<std::mutex> lock(currentModuleMutex);
    currentModule = module;
  }
  return module;
}
