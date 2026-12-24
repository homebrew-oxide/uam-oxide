//: 0:7(1): error: uniform/in/out qualifier on interface block member does not match the interface block
//: 0:7(1): error: invariant qualifiers can be used only in interface block members for shader inputs or outputs
//: 0:8(8): error: keyword 'attribute' cannot be used with interface block member
//: 0:8(25): error: keyword 'varying' cannot be used with interface block member
//: 0:9(9): error: syntax error, unexpected ';'
#version 460
uniform A { in int a; invariant int b; };
in B { attribute int c; varying int d; };
int e = ;
