#include "GpuiModules.h"
#include "MountBatchBuilder.h"

#include <react/renderer/components/rnsvg/Props.h>

#include <algorithm>
#include <folly/json.h>
#include <string>
#include <string_view>
#include <type_traits>
#include <vector>

namespace rngpui {
using namespace facebook::react;

namespace {
constexpr const char* kSvgComponents[] = {
    "RNSVGSvgView",        "RNSVGCircle",         "RNSVGEllipse",
    "RNSVGLine",           "RNSVGPath",           "RNSVGRect",
    "RNSVGGroup",          "RNSVGDefs",           "RNSVGClipPath",
    "RNSVGLinearGradient", "RNSVGRadialGradient", "RNSVGText",
    "RNSVGTSpan",          "RNSVGFilter",         "RNSVGFeBlend",
    "RNSVGFeColorMatrix",  "RNSVGFeComposite",    "RNSVGFeFlood",
    "RNSVGFeGaussianBlur", "RNSVGFeMerge",        "RNSVGFeOffset",
};

template <typename T>
  requires(!std::is_enum_v<T>)
folly::dynamic svgJsonValue(const T& value) {
  return value;
}

template <typename T>
  requires std::is_enum_v<T>
folly::dynamic svgJsonValue(const T& value) {
  return toString(value);
}

folly::dynamic svgJsonValue(const Float& value) {
  return value;
}
folly::dynamic svgJsonValue(const SharedColor& value) {
  return value ? folly::dynamic(argb(value)) : folly::dynamic(nullptr);
}
folly::dynamic svgJsonValue(const std::vector<std::string>& values) {
  folly::dynamic result = folly::dynamic::array();
  for (const auto& value : values)
    result.push_back(value);
  return result;
}
folly::dynamic svgJsonValue(const std::vector<Float>& values) {
  folly::dynamic result = folly::dynamic::array();
  for (auto value : values)
    result.push_back(value);
  return result;
}

bool isDefaultSvgValue(const std::string& value) {
  return value.empty();
}
bool isDefaultSvgValue(const std::vector<std::string>& value) {
  return value.empty();
}
bool isDefaultSvgValue(const std::vector<Float>& value) {
  return value.empty();
}
bool isDefaultSvgValue(const SharedColor& value) {
  return !value;
}
bool isDefaultSvgValue(const folly::dynamic& value) {
  return value.isNull();
}
bool isDefaultSvgValue(const Float& value) {
  return value == 0.0f;
}
bool isDefaultSvgValue(int value) {
  return value == 0;
}
bool isDefaultSvgValue(RNSVGFilterFilterUnits value) {
  return value == RNSVGFilterFilterUnits::ObjectBoundingBox;
}
bool isDefaultSvgValue(RNSVGFilterPrimitiveUnits value) {
  return value == RNSVGFilterPrimitiveUnits::UserSpaceOnUse;
}
bool isDefaultSvgValue(RNSVGFeBlendMode value) {
  return value == RNSVGFeBlendMode::Normal;
}
bool isDefaultSvgValue(RNSVGFeColorMatrixType value) {
  return value == RNSVGFeColorMatrixType::Matrix;
}
bool isDefaultSvgValue(RNSVGFeCompositeOperator1 value) {
  return value == RNSVGFeCompositeOperator1::Over;
}

template <typename T>
bool hasSvgProp(const T& props, std::string_view key) {
  if constexpr (requires { props.propList; }) {
    return std::find(props.propList.begin(), props.propList.end(), key) !=
           props.propList.end();
  } else {
    return true;
  }
}

template <typename T>
folly::dynamic svgPropsJson(const T& props) {
  folly::dynamic result = folly::dynamic::object();
#define RN_GPUI_COPY_SVG_PROP(name)       \
  if constexpr (requires { props.name; }) \
  result[#name] = svgJsonValue(props.name)
#define RN_GPUI_COPY_SVG_PROP_IF(name, condition) \
  if constexpr (requires { props.name; }) {       \
    if (condition)                                \
      result[#name] = svgJsonValue(props.name);   \
  }
#define RN_GPUI_COPY_SVG_NON_DEFAULT(name) \
  RN_GPUI_COPY_SVG_PROP_IF(name, !isDefaultSvgValue(props.name))
#define RN_GPUI_COPY_SVG_OPACITY(name) \
  RN_GPUI_COPY_SVG_PROP_IF(name, props.name != 1.0f)
  // Paint/stroke props are gated by propList here so propList itself and
  // unset defaults (including react-native-svg's default black fill) are
  // omitted. Values inside propList are kept even at defaults so they still
  // override attributes inherited from an ancestor <g>.
#define RN_GPUI_COPY_SVG_PAINT_PROP(name) \
  RN_GPUI_COPY_SVG_PROP_IF(name, hasSvgProp(props, #name))
#define RN_GPUI_COPY_SVG_PAINT_PROP_NON_NULL(name) \
  RN_GPUI_COPY_SVG_PROP_IF(                        \
      name, hasSvgProp(props, #name) && !props.name.isNull())
  RN_GPUI_COPY_SVG_NON_DEFAULT(name);
  RN_GPUI_COPY_SVG_NON_DEFAULT(d);
  RN_GPUI_COPY_SVG_NON_DEFAULT(x);
  RN_GPUI_COPY_SVG_NON_DEFAULT(y);
  RN_GPUI_COPY_SVG_NON_DEFAULT(x1);
  RN_GPUI_COPY_SVG_NON_DEFAULT(y1);
  RN_GPUI_COPY_SVG_NON_DEFAULT(x2);
  RN_GPUI_COPY_SVG_NON_DEFAULT(y2);
  RN_GPUI_COPY_SVG_NON_DEFAULT(fx);
  RN_GPUI_COPY_SVG_NON_DEFAULT(fy);
  RN_GPUI_COPY_SVG_NON_DEFAULT(cx);
  RN_GPUI_COPY_SVG_NON_DEFAULT(cy);
  RN_GPUI_COPY_SVG_NON_DEFAULT(r);
  RN_GPUI_COPY_SVG_NON_DEFAULT(rx);
  RN_GPUI_COPY_SVG_NON_DEFAULT(ry);
  RN_GPUI_COPY_SVG_NON_DEFAULT(gradient);
  RN_GPUI_COPY_SVG_NON_DEFAULT(gradientUnits);
  RN_GPUI_COPY_SVG_NON_DEFAULT(gradientTransform);
  RN_GPUI_COPY_SVG_NON_DEFAULT(width);
  RN_GPUI_COPY_SVG_NON_DEFAULT(height);
  RN_GPUI_COPY_SVG_NON_DEFAULT(vbWidth);
  RN_GPUI_COPY_SVG_NON_DEFAULT(vbHeight);
  RN_GPUI_COPY_SVG_NON_DEFAULT(minX);
  RN_GPUI_COPY_SVG_NON_DEFAULT(minY);
  RN_GPUI_COPY_SVG_NON_DEFAULT(align);
  RN_GPUI_COPY_SVG_NON_DEFAULT(meetOrSlice);
  RN_GPUI_COPY_SVG_OPACITY(opacity);
  RN_GPUI_COPY_SVG_NON_DEFAULT(color);
  RN_GPUI_COPY_SVG_PAINT_PROP(fill);
  RN_GPUI_COPY_SVG_PAINT_PROP(fillOpacity);
  RN_GPUI_COPY_SVG_PAINT_PROP(fillRule);
  RN_GPUI_COPY_SVG_PAINT_PROP(stroke);
  RN_GPUI_COPY_SVG_PAINT_PROP(strokeOpacity);
  RN_GPUI_COPY_SVG_PAINT_PROP_NON_NULL(strokeWidth);
  RN_GPUI_COPY_SVG_PAINT_PROP(strokeLinecap);
  RN_GPUI_COPY_SVG_PAINT_PROP(strokeLinejoin);
  RN_GPUI_COPY_SVG_PAINT_PROP_NON_NULL(strokeDasharray);
  RN_GPUI_COPY_SVG_PAINT_PROP(strokeDashoffset);
  RN_GPUI_COPY_SVG_PAINT_PROP(strokeMiterlimit);
  RN_GPUI_COPY_SVG_NON_DEFAULT(matrix);
  RN_GPUI_COPY_SVG_NON_DEFAULT(mask);
  RN_GPUI_COPY_SVG_NON_DEFAULT(clipPath);
  RN_GPUI_COPY_SVG_NON_DEFAULT(offset);
  RN_GPUI_COPY_SVG_NON_DEFAULT(stopColor);
  RN_GPUI_COPY_SVG_OPACITY(stopOpacity);
  if constexpr (requires { props.filter; }) {
    if constexpr (std::is_same_v<
                      std::remove_cvref_t<decltype(props.filter)>,
                      std::string>) {
      if (!props.filter.empty())
        result["filter"] = props.filter;
    }
  }
  RN_GPUI_COPY_SVG_NON_DEFAULT(filterUnits);
  RN_GPUI_COPY_SVG_NON_DEFAULT(primitiveUnits);
  RN_GPUI_COPY_SVG_NON_DEFAULT(result);
  RN_GPUI_COPY_SVG_NON_DEFAULT(in1);
  RN_GPUI_COPY_SVG_NON_DEFAULT(in2);
  RN_GPUI_COPY_SVG_NON_DEFAULT(mode);
  RN_GPUI_COPY_SVG_NON_DEFAULT(type);
  RN_GPUI_COPY_SVG_NON_DEFAULT(values);
  RN_GPUI_COPY_SVG_NON_DEFAULT(operator1);
  RN_GPUI_COPY_SVG_NON_DEFAULT(k1);
  RN_GPUI_COPY_SVG_NON_DEFAULT(k2);
  RN_GPUI_COPY_SVG_NON_DEFAULT(k3);
  RN_GPUI_COPY_SVG_NON_DEFAULT(k4);
  RN_GPUI_COPY_SVG_NON_DEFAULT(dx);
  RN_GPUI_COPY_SVG_NON_DEFAULT(dy);
  // Keep edgeMode (Props.h defaults to "none", SVG defaults to "duplicate")
  // and stdDeviationX/Y (Rust falls back Y to X and skips both if X is absent).
  RN_GPUI_COPY_SVG_PROP(edgeMode);
  RN_GPUI_COPY_SVG_NON_DEFAULT(floodColor);
  RN_GPUI_COPY_SVG_OPACITY(floodOpacity);
  RN_GPUI_COPY_SVG_PROP(stdDeviationX);
  RN_GPUI_COPY_SVG_PROP(stdDeviationY);
  RN_GPUI_COPY_SVG_NON_DEFAULT(nodes);
#undef RN_GPUI_COPY_SVG_PAINT_PROP_NON_NULL
#undef RN_GPUI_COPY_SVG_PAINT_PROP
#undef RN_GPUI_COPY_SVG_OPACITY
#undef RN_GPUI_COPY_SVG_NON_DEFAULT
#undef RN_GPUI_COPY_SVG_PROP_IF
#undef RN_GPUI_COPY_SVG_PROP
  return result;
}

folly::dynamic svgPropsJson(const std::string& component, const Props& props) {
#define RN_GPUI_SVG_PROPS(tag, type)                    \
  if (component == tag) {                               \
    if (auto typed = dynamic_cast<const type*>(&props)) \
      return svgPropsJson(*typed);                      \
  }
  RN_GPUI_SVG_PROPS("RNSVGSvgView", RNSVGSvgViewProps)
  RN_GPUI_SVG_PROPS("RNSVGCircle", RNSVGCircleProps)
  RN_GPUI_SVG_PROPS("RNSVGEllipse", RNSVGEllipseProps)
  RN_GPUI_SVG_PROPS("RNSVGLine", RNSVGLineProps)
  RN_GPUI_SVG_PROPS("RNSVGPath", RNSVGPathProps)
  RN_GPUI_SVG_PROPS("RNSVGRect", RNSVGRectProps)
  RN_GPUI_SVG_PROPS("RNSVGGroup", RNSVGGroupProps)
  RN_GPUI_SVG_PROPS("RNSVGDefs", RNSVGDefsProps)
  RN_GPUI_SVG_PROPS("RNSVGClipPath", RNSVGClipPathProps)
  RN_GPUI_SVG_PROPS("RNSVGLinearGradient", RNSVGLinearGradientProps)
  RN_GPUI_SVG_PROPS("RNSVGRadialGradient", RNSVGRadialGradientProps)
  RN_GPUI_SVG_PROPS("RNSVGText", RNSVGTextProps)
  RN_GPUI_SVG_PROPS("RNSVGTSpan", RNSVGTSpanProps)
  RN_GPUI_SVG_PROPS("RNSVGFilter", RNSVGFilterProps)
  RN_GPUI_SVG_PROPS("RNSVGFeBlend", RNSVGFeBlendProps)
  RN_GPUI_SVG_PROPS("RNSVGFeColorMatrix", RNSVGFeColorMatrixProps)
  RN_GPUI_SVG_PROPS("RNSVGFeComposite", RNSVGFeCompositeProps)
  RN_GPUI_SVG_PROPS("RNSVGFeFlood", RNSVGFeFloodProps)
  RN_GPUI_SVG_PROPS("RNSVGFeGaussianBlur", RNSVGFeGaussianBlurProps)
  RN_GPUI_SVG_PROPS("RNSVGFeMerge", RNSVGFeMergeProps)
  RN_GPUI_SVG_PROPS("RNSVGFeOffset", RNSVGFeOffsetProps)
#undef RN_GPUI_SVG_PROPS
  return folly::dynamic::object();
}

} // namespace

void rn_gpui_install_svg_module() {
  for (const char* component : kSvgComponents) {
    registerComponentProps(
        component, [](const std::string& name, const ShadowView& view) {
          if (!view.props)
            return std::string("{}");
          return folly::toJson(svgPropsJson(name, *view.props));
        });
  }
}

} // namespace rngpui
