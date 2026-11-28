import React from 'react';
import { StyleSheet, View } from 'react-native';
import Svg, {
  Defs,
  LinearGradient,
  RadialGradient,
  Rect,
  Stop,
} from 'react-native-svg';

export function SvgGradientFixture() {
  return (
    <View testID="svg-gradient-root" style={styles.root}>
      <View testID="svg-linear-scrim" style={styles.scrimBox}>
        <Svg width="100%" height="100%" preserveAspectRatio="none">
          <Defs>
            <LinearGradient id="scrim" x1="0%" y1="0%" x2="100%" y2="0%">
              <Stop offset="0%" stopColor="#09090b" stopOpacity={0} />
              <Stop offset="100%" stopColor="#09090b" stopOpacity={1} />
            </LinearGradient>
          </Defs>
          <Rect x="0" y="0" width="100%" height="100%" fill="url(#scrim)" />
        </Svg>
      </View>

      <View testID="svg-linear-user-space" style={styles.box100x40}>
        <Svg width={100} height={40}>
          <Defs>
            <LinearGradient
              id="userSpace"
              gradientUnits="userSpaceOnUse"
              x1={25}
              y1={0}
              x2={75}
              y2={0}
            >
              <Stop offset="0%" stopColor="#ff0000" />
              <Stop offset="100%" stopColor="#0000ff" />
            </LinearGradient>
          </Defs>
          <Rect x={0} y={0} width={100} height={40} fill="url(#userSpace)" />
        </Svg>
      </View>

      <View testID="svg-linear-transform" style={styles.box100x40}>
        <Svg width={100} height={40}>
          <Defs>
            <LinearGradient
              id="rotated"
              x1="0%"
              y1="0%"
              x2="100%"
              y2="0%"
              gradientTransform="rotate(90 0.5 0.5)"
            >
              <Stop offset="0%" stopColor="#00ff00" />
              <Stop offset="100%" stopColor="#0000ff" />
            </LinearGradient>
          </Defs>
          <Rect x={0} y={0} width={100} height={40} fill="url(#rotated)" />
        </Svg>
      </View>

      <View testID="svg-gradient-stroke" style={styles.box100x40}>
        <Svg width={100} height={40}>
          <Defs>
            <LinearGradient id="strokeGrad" x1="0%" y1="0%" x2="100%" y2="0%">
              <Stop offset="0%" stopColor="#ff0000" />
              <Stop offset="100%" stopColor="#00ff00" />
            </LinearGradient>
          </Defs>
          <Rect
            x={10}
            y={10}
            width={80}
            height={20}
            fill="none"
            stroke="url(#strokeGrad)"
            strokeWidth={8}
          />
        </Svg>
      </View>

      <View style={styles.row}>
        <View testID="svg-radial-r" style={styles.box100}>
          <Svg width={100} height={100}>
            <Defs>
              <RadialGradient id="rad" cx="50%" cy="50%" r="25%">
                <Stop offset="0%" stopColor="#ffffff" />
                <Stop offset="100%" stopColor="#0000ff" />
              </RadialGradient>
            </Defs>
            <Rect x={0} y={0} width={100} height={100} fill="url(#rad)" />
          </Svg>
        </View>

        <View testID="svg-radial-focal" style={styles.box100}>
          <Svg width={100} height={100}>
            <Defs>
              <RadialGradient
                id="radFocal"
                cx="50%"
                cy="50%"
                r="45%"
                fx="25%"
                fy="50%"
              >
                <Stop offset="0%" stopColor="#ffffff" />
                <Stop offset="100%" stopColor="#000000" />
              </RadialGradient>
            </Defs>
            <Rect x={0} y={0} width={100} height={100} fill="url(#radFocal)" />
          </Svg>
        </View>

        <View testID="svg-radial-elliptical" style={styles.box100}>
          <Svg width={100} height={100}>
            <Defs>
              <RadialGradient
                id="radEllipse"
                cx="50%"
                cy="50%"
                rx="45%"
                ry="15%"
              >
                <Stop offset="0%" stopColor="#ffffff" />
                <Stop offset="100%" stopColor="#000000" />
              </RadialGradient>
            </Defs>
            <Rect
              x={0}
              y={0}
              width={100}
              height={100}
              fill="url(#radEllipse)"
            />
          </Svg>
        </View>
      </View>
    </View>
  );
}

const styles = StyleSheet.create({
  root: {
    flex: 1,
    backgroundColor: '#ffffff',
    padding: 20,
    gap: 12,
    alignItems: 'flex-start',
  },
  scrimBox: {
    width: 120,
    height: 40,
    backgroundColor: '#ef4444',
  },
  box100x40: {
    width: 100,
    height: 40,
    backgroundColor: '#ffffff',
  },
  row: {
    flexDirection: 'row',
    gap: 12,
  },
  box100: {
    width: 100,
    height: 100,
    backgroundColor: '#ffffff',
  },
});
