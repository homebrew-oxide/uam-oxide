#version 120
attribute vec4 position;
varying vec4 v;
void main() {
    gl_Position = gl_ModelViewProjectionMatrix * position;
    v = gl_NormalMatrix[1].xyzz * gl_LightModel.ambient
        + gl_FrontMaterial.ambient + gl_ModelViewMatrixInverseTranspose[3];
    v.x += gl_DepthRange.diff + gl_Point.size;
}
