#pragma once

#include <cstdint>
#include <functional>
#include <mutex>
#include <utility>
#include <vector>

namespace gpui_worklets {

class FrameScheduler {
 public:
  struct Hooks {
    std::function<void(bool)> setFramesRequested;
    std::function<void(uint64_t)> reportPendingWork;
    std::function<bool()> hasPendingUIJobs;
    std::function<bool()> isPendingWorkReportingEnabled;
  };

  explicit FrameScheduler(Hooks hooks) : hooks_(std::move(hooks)) {}

  void requestAnimationFrame(std::function<void(double)> callback) {
    std::lock_guard<std::mutex> lock(mutex_);
    if (shutDown_) {
      return;
    }
    frameCallbacks_.push_back(std::move(callback));
    setFramesRequestedLocked(true);
  }

  void requestFlush() {
    std::lock_guard<std::mutex> lock(mutex_);
    if (shutDown_ || pendingFlush_) {
      return;
    }
    pendingFlush_ = true;
    updatePendingWorkLocked();
    setFramesRequestedLocked(true);
  }

  void noteUIJobScheduled() {
    std::lock_guard<std::mutex> lock(mutex_);
    if (shutDown_) {
      return;
    }
    setFramesRequestedLocked(true);
  }

  uint64_t setAfterFrame(std::function<void()> afterFrame) {
    std::lock_guard<std::mutex> lock(mutex_);
    if (shutDown_) {
      return 0;
    }
    afterFrame_ = std::move(afterFrame);
    afterFrameToken_ = afterFrame_ ? ++nextAfterFrameToken_ : 0;
    return afterFrameToken_;
  }

  void clearAfterFrame(uint64_t token) {
    if (token == 0) {
      return;
    }
    std::lock_guard<std::mutex> lock(mutex_);
    if (afterFrameToken_ == token) {
      afterFrame_ = nullptr;
      afterFrameToken_ = 0;
    }
  }

  void setPendingRafCount(uint64_t count) {
    std::lock_guard<std::mutex> lock(mutex_);
    if (shutDown_) {
      return;
    }
    pendingRafCount_ = count;
    updatePendingWorkLocked();
  }

  void runFrame(
      const std::function<void()>& preFrame,
      const std::function<void(std::function<void(double)>&)>& invokeCallback,
      const std::function<void(std::function<void()>&)>& invokeAfterFrame) {
    {
      std::lock_guard<std::mutex> lock(mutex_);
      if (shutDown_) {
        return;
      }
    }
    if (preFrame) {
      preFrame();
    }
    std::vector<std::function<void(double)>> callbacks;
    {
      std::lock_guard<std::mutex> lock(mutex_);
      if (shutDown_) {
        return;
      }
      callbacks.swap(frameCallbacks_);
    }
    for (auto& callback : callbacks) {
      invokeCallback(callback);
    }
    std::function<void()> afterFrame;
    {
      std::lock_guard<std::mutex> lock(mutex_);
      if (shutDown_) {
        return;
      }
      const bool hadPendingFlush = pendingFlush_;
      pendingFlush_ = false;
      updatePendingWorkLocked();
      if (!callbacks.empty() || hadPendingFlush) {
        afterFrame = afterFrame_;
      }
    }
    if (afterFrame) {
      invokeAfterFrame(afterFrame);
    }
    {
      std::lock_guard<std::mutex> lock(mutex_);
      if (shutDown_) {
        return;
      }
      const bool hasUIJobs =
          hooks_.hasPendingUIJobs && hooks_.hasPendingUIJobs();
      if (frameCallbacks_.empty() && !pendingFlush_ && !hasUIJobs) {
        setFramesRequestedLocked(false);
      }
    }
  }

  void shutdown() {
    std::lock_guard<std::mutex> lock(mutex_);
    if (shutDown_) {
      return;
    }
    shutDown_ = true;
    pendingFlush_ = false;
    pendingRafCount_ = 0;
    frameCallbacks_.clear();
    afterFrame_ = nullptr;
    afterFrameToken_ = 0;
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
  void updatePendingWorkLocked() {
    if (!hooks_.reportPendingWork ||
        (hooks_.isPendingWorkReportingEnabled &&
         !hooks_.isPendingWorkReportingEnabled())) {
      return;
    }
    const uint64_t total = pendingRafCount_ + (pendingFlush_ ? 1 : 0);
    if (total != lastReportedPendingWork_) {
      lastReportedPendingWork_ = total;
      hooks_.reportPendingWork(total);
    }
  }

  void setFramesRequestedLocked(bool needed) {
    if (framesRequested_ == needed) {
      return;
    }
    framesRequested_ = needed;
    if (hooks_.setFramesRequested) {
      hooks_.setFramesRequested(needed);
    }
  }

  Hooks hooks_;
  std::mutex mutex_;
  bool shutDown_{false};
  bool pendingFlush_{false};
  bool framesRequested_{false};
  uint64_t pendingRafCount_{0};
  uint64_t lastReportedPendingWork_{0};
  uint64_t nextAfterFrameToken_{0};
  uint64_t afterFrameToken_{0};
  std::vector<std::function<void(double)>> frameCallbacks_;
  std::function<void()> afterFrame_;
};

} // namespace gpui_worklets
