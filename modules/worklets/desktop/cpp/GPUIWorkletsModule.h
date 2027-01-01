#pragma once

#include "GPUIFrameScheduler.h"

#include <GPUIWorkletsSpec.h>
#include <ReactCommon/CallInvoker.h>
#include <ReactCommon/TurboModule.h>
#include <worklets/NativeModules/WorkletsModuleProxy.h>
#include <worklets/NativeModules/WorkletsModuleProxyInitializer.h>
#include <worklets/Tools/JSScheduler.h>
#include <worklets/Tools/RNRuntimeStatus.h>
#include <worklets/Tools/UIScheduler.h>

#include <cstdint>
#include <functional>
#include <memory>

namespace gpui_worklets {
bool isOnMainThread();
void noteMainThread();

class Module final : public facebook::react::NativeWorkletsModuleSpec<Module> {
 public:
  explicit Module(
      std::shared_ptr<facebook::react::CallInvoker> jsInvoker,
      uint64_t generation = 0);
  ~Module() override;

  void onFrame(double timestampMs);
  void requestAnimationFrame(std::function<void(double)> callback);
  /// Marks a UI prop flush pending and ensures the next display frame runs.
  void requestFlush();
  /// Records that a cross-thread UI job was queued and ensures a frame runs.
  void noteUIJobScheduled();
  /// Updates the test-driver pending RAF counter without clobbering pending
  /// flush work.
  void setPendingRafCount(uint64_t count);
  /// Runs after every frame's animation callbacks or pending flush, as the
  /// display link's handler does on iOS. Returns an ownership token that
  /// `clearAfterFrame` checks so a stale module teardown cannot clear a newer
  /// registration.
  uint64_t setAfterFrame(std::function<void()> afterFrame);
  void clearAfterFrame(uint64_t token);
  void shutdown();
  std::shared_ptr<worklets::WorkletRuntime> uiRuntime() const;
  std::shared_ptr<worklets::UIScheduler> uiScheduler() const;

  bool installTurboModule(
      facebook::jsi::Runtime& runtime,
      bool bundleModeEnabled);
  bool prepareBundleMode(facebook::jsi::Runtime& runtime);
  bool start(facebook::jsi::Runtime& runtime);
  bool toggleSlowAnimationsOnUIRuntime(facebook::jsi::Runtime& runtime);

 private:
  void initialize(facebook::jsi::Runtime& runtime);
  bool hasPendingUIJobs() const;

  uint64_t generation_{0};
  std::shared_ptr<worklets::UIScheduler> uiScheduler_;
  std::shared_ptr<worklets::JSScheduler> jsScheduler_;
  std::shared_ptr<worklets::RNRuntimeStatus> runtimeStatus_;
  std::shared_ptr<worklets::WorkletsModuleProxyInitializer> initializer_;
  std::shared_ptr<worklets::WorkletsModuleProxy> proxy_;
  FrameScheduler scheduler_;
};

void onFrame(double timestampMs);
std::shared_ptr<Module> currentModule();
std::shared_ptr<facebook::react::TurboModule> createModule(
    const std::string& name,
    std::shared_ptr<facebook::react::CallInvoker> jsInvoker);

} // namespace gpui_worklets

std::shared_ptr<facebook::react::TurboModule> create_gpui_worklets_module(
    const std::string& name,
    std::shared_ptr<facebook::react::CallInvoker> jsInvoker);
