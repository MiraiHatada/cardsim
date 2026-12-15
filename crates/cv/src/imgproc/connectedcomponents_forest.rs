// `data/dev/opencv-4.14.0/modules/imgproc/src/ccl_bolelli_forest*.inc.hpp` を
// 一度きりのPythonの道具 `generate_forest.py` で移したもの。
// OpenCV の部分の条件はApache-2.0。元の表示：
//
// This file is part of OpenCV project.
// It is subject to the license terms in the LICENSE file found in the top-level directory
// of this distribution and at http://opencv.org/license.html.
//
// 2021 Federico Bolelli <federico.bolelli@unimore.it>
// 2021 Stefano Allegretti <stefano.allegretti@unimore.it>
// 2021 Costantino Grana <costantino.grana@unimore.it>
//
// This file has been automatically generated using GRAPHGEN (https://github.com/prittt/GRAPHGEN)
// and taken from the YACCLAB repository (https://github.com/prittt/YACCLAB).
//! 塊のラベルの1回目の走査の判定の木（Spaghetti の8近傍）。
#![expect(
    clippy::if_same_then_else,
    clippy::needless_return,
    reason = "the generated trees keep the original branches and returns"
)]

use super::connectedcomponents::Scan;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Forest {
    Tree0,
    Tree1,
    Tree2,
    Tree3,
    Tree4,
    Tree5,
    Tree6,
    Tree7,
    Tree8,
    Tree9,
    Tree10,
    Tree11,
    Tree12,
    Break00,
    Break01,
    Break02,
    Break03,
    Break04,
    Break05,
    Break06,
    Break07,
    Break08,
    Break10,
    Break11,
    Break12,
    Break13,
    Break14,
    Break15,
    Break16,
    Break17,
    Break18,
    Break19,
    Break110,
    Break111,
    Break112,
}

#[inline(always)]
fn forest_node_1(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(-1, 1) {
        scan.action_4();
        return Some(Forest::Tree11);
    } else {
        if scan.foreground(0, 1) {
            return forest_node_3(scan);
        } else {
            if scan.foreground(-1, 0) {
                scan.action_4();
                return Some(Forest::Tree10);
            } else {
                scan.action_2();
                return Some(Forest::Tree9);
            }
        }
    }
}

#[inline(always)]
fn forest_node_3(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(-1, 2) {
        if scan.foreground(-1, 0) {
            return forest_node_5(scan);
        } else {
            scan.action_5();
            return Some(Forest::Tree5);
        }
    } else {
        if scan.foreground(-1, 0) {
            scan.action_4();
            return Some(Forest::Tree4);
        } else {
            scan.action_2();
            return Some(Forest::Tree3);
        }
    }
}

#[inline(always)]
fn forest_node_5(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(-2, 1) {
        scan.action_5();
        return Some(Forest::Tree5);
    } else {
        scan.action_10();
        return Some(Forest::Tree5);
    }
}

#[inline(always)]
fn forest_node_8(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(1, 0) {
        if scan.foreground(0, 1) {
            return forest_node_10(scan);
        } else {
            scan.action_2();
            return Some(Forest::Tree7);
        }
    } else {
        return forest_node_11(scan);
    }
}

#[inline(always)]
fn forest_node_10(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(-1, 1) {
        scan.action_4();
        return Some(Forest::Tree6);
    } else {
        return forest_node_3(scan);
    }
}

#[inline(always)]
fn forest_node_11(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(0, 1) {
        return forest_node_10(scan);
    } else {
        return forest_node_12(scan);
    }
}

#[inline(always)]
fn forest_node_12(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(1, 1) {
        scan.action_2();
        return Some(Forest::Tree2);
    } else {
        scan.action_1();
        return Some(Forest::Tree1);
    }
}

#[inline(always)]
fn forest_node_13(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(-1, 1) {
        if scan.foreground(-1, 0) {
            scan.action_4();
            return Some(Forest::Tree11);
        } else {
            if scan.foreground(-1, -1) {
                return forest_node_16(scan);
            } else {
                scan.action_4();
                return Some(Forest::Tree11);
            }
        }
    } else {
        if scan.foreground(0, 1) {
            if scan.foreground(-1, 2) {
                if scan.foreground(-1, 0) {
                    return forest_node_5(scan);
                } else {
                    if scan.foreground(-1, -1) {
                        return forest_node_21(scan);
                    } else {
                        scan.action_5();
                        return Some(Forest::Tree5);
                    }
                }
            } else {
                if scan.foreground(-1, 0) {
                    scan.action_4();
                    return Some(Forest::Tree4);
                } else {
                    if scan.foreground(-1, -1) {
                        scan.action_3();
                        return Some(Forest::Tree3);
                    } else {
                        scan.action_2();
                        return Some(Forest::Tree3);
                    }
                }
            }
        } else {
            if scan.foreground(-1, 0) {
                scan.action_4();
                return Some(Forest::Tree10);
            } else {
                if scan.foreground(-1, -1) {
                    scan.action_3();
                    return Some(Forest::Tree9);
                } else {
                    scan.action_2();
                    return Some(Forest::Tree9);
                }
            }
        }
    }
}

#[inline(always)]
fn forest_node_16(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(-2, 0) {
        scan.action_4();
        return Some(Forest::Tree11);
    } else {
        scan.action_7();
        return Some(Forest::Tree11);
    }
}

#[inline(always)]
fn forest_node_21(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(-2, 1) {
        if scan.foreground(-2, 0) {
            scan.action_5();
            return Some(Forest::Tree5);
        } else {
            scan.action_8();
            return Some(Forest::Tree5);
        }
    } else {
        scan.action_8();
        return Some(Forest::Tree5);
    }
}

#[inline(always)]
fn forest_node_27(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(-1, 1) {
        if scan.foreground(-1, 0) {
            scan.action_11();
            return Some(Forest::Tree11);
        } else {
            if scan.foreground(-1, -1) {
                if scan.foreground(-2, 0) {
                    scan.action_11();
                    return Some(Forest::Tree11);
                } else {
                    scan.action_14();
                    return Some(Forest::Tree11);
                }
            } else {
                scan.action_11();
                return Some(Forest::Tree11);
            }
        }
    } else {
        if scan.foreground(0, 1) {
            if scan.foreground(-1, 2) {
                if scan.foreground(-1, 0) {
                    if scan.foreground(-2, 1) {
                        scan.action_12();
                        return Some(Forest::Tree5);
                    } else {
                        scan.action_16();
                        return Some(Forest::Tree5);
                    }
                } else {
                    if scan.foreground(-1, -1) {
                        if scan.foreground(-2, 1) {
                            if scan.foreground(-2, 0) {
                                scan.action_12();
                                return Some(Forest::Tree5);
                            } else {
                                scan.action_15();
                                return Some(Forest::Tree5);
                            }
                        } else {
                            scan.action_15();
                            return Some(Forest::Tree5);
                        }
                    } else {
                        scan.action_12();
                        return Some(Forest::Tree5);
                    }
                }
            } else {
                if scan.foreground(-1, -1) {
                    scan.action_9();
                    return Some(Forest::Tree8);
                } else {
                    return forest_node_39(scan);
                }
            }
        } else {
            if scan.foreground(-1, -1) {
                scan.action_9();
                return Some(Forest::Tree12);
            } else {
                return forest_node_41(scan);
            }
        }
    }
}

#[inline(always)]
fn forest_node_39(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(-1, 0) {
        scan.action_11();
        return Some(Forest::Tree4);
    } else {
        scan.action_6();
        return Some(Forest::Tree3);
    }
}

#[inline(always)]
fn forest_node_41(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(-1, 0) {
        scan.action_11();
        return Some(Forest::Tree10);
    } else {
        scan.action_6();
        return Some(Forest::Tree9);
    }
}

#[inline(always)]
fn forest_node_44(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(-1, 1) {
        scan.action_11();
        return Some(Forest::Tree6);
    } else {
        return forest_node_45(scan);
    }
}

#[inline(always)]
fn forest_node_45(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(-1, 2) {
        if scan.foreground(-2, 1) {
            scan.action_12();
            return Some(Forest::Tree5);
        } else {
            if scan.foreground(-1, 0) {
                scan.action_16();
                return Some(Forest::Tree5);
            } else {
                scan.action_12();
                return Some(Forest::Tree5);
            }
        }
    } else {
        return forest_node_39(scan);
    }
}

#[inline(always)]
fn forest_node_50(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(-1, 2) {
        scan.action_12();
        return Some(Forest::Tree5);
    } else {
        scan.action_6();
        return Some(Forest::Tree8);
    }
}

#[inline(always)]
fn forest_node_54(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(0, 1) {
        if scan.foreground(-1, 1) {
            scan.action_4();
            return Some(Forest::Tree6);
        } else {
            if scan.foreground(-1, 2) {
                scan.action_5();
                return Some(Forest::Tree5);
            } else {
                scan.action_2();
                return Some(Forest::Tree3);
            }
        }
    } else {
        return forest_node_12(scan);
    }
}

#[inline(always)]
fn forest_node_59(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(-2, -1) {
        scan.action_4();
        return Some(Forest::Tree11);
    } else {
        scan.action_11();
        return Some(Forest::Tree11);
    }
}

#[inline(always)]
fn forest_node_61(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(-1, 2) {
        if scan.foreground(-2, 1) {
            if scan.foreground(-2, 0) {
                return forest_node_64(scan);
            } else {
                scan.action_12();
                return Some(Forest::Tree5);
            }
        } else {
            scan.action_12();
            return Some(Forest::Tree5);
        }
    } else {
        scan.action_6();
        return Some(Forest::Tree8);
    }
}

#[inline(always)]
fn forest_node_64(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(-2, -1) {
        scan.action_5();
        return Some(Forest::Tree5);
    } else {
        scan.action_12();
        return Some(Forest::Tree5);
    }
}

#[inline(always)]
fn forest_node_69(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(-2, -1) {
        scan.action_4();
        return Some(Forest::Tree6);
    } else {
        scan.action_11();
        return Some(Forest::Tree6);
    }
}

#[inline(always)]
fn forest_node_72(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(-1, 2) {
        if scan.foreground(-2, 1) {
            scan.action_5();
            return Some(Forest::Tree5);
        } else {
            scan.action_12();
            return Some(Forest::Tree5);
        }
    } else {
        scan.action_6();
        return Some(Forest::Tree8);
    }
}

#[inline(always)]
fn forest_node_80(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(-1, 1) {
        return forest_node_81(scan);
    } else {
        if scan.foreground(0, 1) {
            return forest_node_84(scan);
        } else {
            scan.action_6();
            return Some(Forest::Tree12);
        }
    }
}

#[inline(always)]
fn forest_node_81(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(-1, 0) {
        scan.action_4();
        return Some(Forest::Tree11);
    } else {
        if scan.foreground(-2, 0) {
            scan.action_4();
            return Some(Forest::Tree11);
        } else {
            scan.action_11();
            return Some(Forest::Tree11);
        }
    }
}

#[inline(always)]
fn forest_node_84(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(-1, 2) {
        return forest_node_85(scan);
    } else {
        scan.action_6();
        return Some(Forest::Tree8);
    }
}

#[inline(always)]
fn forest_node_85(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(-2, 1) {
        return forest_node_86(scan);
    } else {
        scan.action_12();
        return Some(Forest::Tree5);
    }
}

#[inline(always)]
fn forest_node_86(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(-1, 0) {
        scan.action_5();
        return Some(Forest::Tree5);
    } else {
        if scan.foreground(-2, 0) {
            scan.action_5();
            return Some(Forest::Tree5);
        } else {
            scan.action_12();
            return Some(Forest::Tree5);
        }
    }
}

#[inline(always)]
fn forest_node_90(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(-1, 1) {
        return forest_node_91(scan);
    } else {
        return forest_node_84(scan);
    }
}

#[inline(always)]
fn forest_node_91(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(-1, 0) {
        scan.action_4();
        return Some(Forest::Tree6);
    } else {
        if scan.foreground(-2, 0) {
            scan.action_4();
            return Some(Forest::Tree6);
        } else {
            scan.action_11();
            return Some(Forest::Tree6);
        }
    }
}

#[inline(always)]
fn forest_node_94(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(1, 0) {
        if scan.foreground(0, 1) {
            if scan.foreground(1, -1) {
                return forest_node_44(scan);
            } else {
                return forest_node_10(scan);
            }
        } else {
            return forest_node_97(scan);
        }
    } else {
        return forest_node_11(scan);
    }
}

#[inline(always)]
fn forest_node_97(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(1, -1) {
        scan.action_6();
        return Some(Forest::Tree7);
    } else {
        scan.action_2();
        return Some(Forest::Tree7);
    }
}

#[inline(always)]
fn forest_node_102(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(-1, 2) {
        if scan.foreground(-2, 1) {
            if scan.foreground(-2, 0) {
                if scan.foreground(-1, -2) {
                    return forest_node_64(scan);
                } else {
                    scan.action_12();
                    return Some(Forest::Tree5);
                }
            } else {
                scan.action_12();
                return Some(Forest::Tree5);
            }
        } else {
            scan.action_12();
            return Some(Forest::Tree5);
        }
    } else {
        scan.action_6();
        return Some(Forest::Tree8);
    }
}

#[inline(always)]
fn forest_node_116(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(-2, -1) {
        return forest_node_81(scan);
    } else {
        scan.action_11();
        return Some(Forest::Tree11);
    }
}

#[inline(always)]
fn forest_node_118(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(-1, 2) {
        if scan.foreground(-2, 1) {
            return forest_node_120(scan);
        } else {
            if scan.foreground(-1, 0) {
                return forest_node_122(scan);
            } else {
                scan.action_12();
                return Some(Forest::Tree5);
            }
        }
    } else {
        if scan.foreground(-1, 0) {
            return forest_node_124(scan);
        } else {
            scan.action_6();
            return Some(Forest::Tree3);
        }
    }
}

#[inline(always)]
fn forest_node_120(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(-2, -1) {
        return forest_node_86(scan);
    } else {
        scan.action_12();
        return Some(Forest::Tree5);
    }
}

#[inline(always)]
fn forest_node_122(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(-2, -1) {
        scan.action_12();
        return Some(Forest::Tree5);
    } else {
        scan.action_16();
        return Some(Forest::Tree5);
    }
}

#[inline(always)]
fn forest_node_124(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(-2, -1) {
        scan.action_4();
        return Some(Forest::Tree4);
    } else {
        scan.action_11();
        return Some(Forest::Tree4);
    }
}

#[inline(always)]
fn forest_node_126(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(-2, -1) {
        scan.action_4();
        return Some(Forest::Tree10);
    } else {
        scan.action_11();
        return Some(Forest::Tree10);
    }
}

#[inline(always)]
fn forest_node_131(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(-2, -1) {
        return forest_node_91(scan);
    } else {
        scan.action_11();
        return Some(Forest::Tree6);
    }
}

#[inline(always)]
fn forest_node_154(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(-1, 2) {
        if scan.foreground(-2, 1) {
            if scan.foreground(-1, -2) {
                return forest_node_120(scan);
            } else {
                scan.action_12();
                return Some(Forest::Tree5);
            }
        } else {
            if scan.foreground(-1, 0) {
                if scan.foreground(-1, -2) {
                    return forest_node_122(scan);
                } else {
                    scan.action_16();
                    return Some(Forest::Tree5);
                }
            } else {
                scan.action_12();
                return Some(Forest::Tree5);
            }
        }
    } else {
        if scan.foreground(-1, 0) {
            if scan.foreground(-1, -2) {
                return forest_node_124(scan);
            } else {
                scan.action_11();
                return Some(Forest::Tree4);
            }
        } else {
            scan.action_6();
            return Some(Forest::Tree3);
        }
    }
}

#[inline(always)]
fn forest_node_168(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(-1, 0) {
        scan.action_4();
    } else {
        scan.action_2();
    }
    return None;
}

#[inline(always)]
fn forest_node_169(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(1, 0) {
        scan.action_2();
    } else {
        scan.action_1();
    }
    return None;
}

#[inline(always)]
fn forest_node_170(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(-1, 0) {
        scan.action_4();
    } else {
        if scan.foreground(-1, -1) {
            scan.action_3();
        } else {
            scan.action_2();
        }
    }
    return None;
}

#[inline(always)]
fn forest_node_172(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(-1, -1) {
        scan.action_9();
    } else {
        return forest_node_173(scan);
    }
    return None;
}

#[inline(always)]
fn forest_node_173(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(-1, 0) {
        scan.action_11();
    } else {
        scan.action_6();
    }
    return None;
}

#[inline(always)]
fn forest_node_174(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(1, 0) {
        scan.action_6();
    } else {
        scan.action_1();
    }
    return None;
}

#[inline(always)]
fn forest_node_176(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(1, 0) {
        return forest_node_177(scan);
    } else {
        scan.action_1();
    }
    return None;
}

#[inline(always)]
fn forest_node_177(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(1, -1) {
        scan.action_6();
    } else {
        scan.action_2();
    }
    return None;
}

#[inline(always)]
fn forest_node_180(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(-1, 0) {
        return forest_node_181(scan);
    } else {
        scan.action_6();
    }
    return None;
}

#[inline(always)]
fn forest_node_181(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(-2, -1) {
        scan.action_4();
    } else {
        scan.action_11();
    }
    return None;
}

#[inline(always)]
fn forest_node_184(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(-1, 0) {
        scan.action_4();
    } else {
        scan.action_3();
    }
    return None;
}

#[inline(always)]
fn forest_node_186(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(1, -1) {
        scan.action_6();
    } else {
        if scan.foreground(0, -1) {
            scan.action_6();
        } else {
            scan.action_2();
        }
    }
    return None;
}

#[inline(always)]
fn forest_node_189(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(-1, 0) {
        return forest_node_190(scan);
    } else {
        scan.action_6();
    }
    return None;
}

#[inline(always)]
fn forest_node_190(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(-1, -2) {
        return forest_node_181(scan);
    } else {
        scan.action_11();
    }
    return None;
}

#[inline(always)]
fn forest_node_191(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(-1, 1) {
        scan.action_4();
    } else {
        return forest_node_168(scan);
    }
    return None;
}

#[inline(always)]
fn forest_node_192(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(1, 0) {
        if scan.foreground(0, 1) {
            return forest_node_191(scan);
        } else {
            scan.action_2();
        }
    } else {
        return forest_node_194(scan);
    }
    return None;
}

#[inline(always)]
fn forest_node_194(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(0, 1) {
        return forest_node_191(scan);
    } else {
        return forest_node_195(scan);
    }
}

#[inline(always)]
fn forest_node_195(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(1, 1) {
        scan.action_2();
    } else {
        scan.action_1();
    }
    return None;
}

#[inline(always)]
fn forest_node_196(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(-1, 1) {
        if scan.foreground(-1, 0) {
            scan.action_4();
        } else {
            if scan.foreground(-1, -1) {
                return forest_node_199(scan);
            } else {
                scan.action_4();
            }
        }
    } else {
        return forest_node_170(scan);
    }
    return None;
}

#[inline(always)]
fn forest_node_199(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(-2, 0) {
        scan.action_4();
    } else {
        scan.action_7();
    }
    return None;
}

#[inline(always)]
fn forest_node_200(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(-1, 1) {
        if scan.foreground(-1, 0) {
            scan.action_11();
        } else {
            if scan.foreground(-1, -1) {
                if scan.foreground(-2, 0) {
                    scan.action_11();
                } else {
                    scan.action_14();
                }
            } else {
                scan.action_11();
            }
        }
    } else {
        return forest_node_172(scan);
    }
    return None;
}

#[inline(always)]
fn forest_node_206(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(-1, 1) {
        scan.action_11();
    } else {
        return forest_node_173(scan);
    }
    return None;
}

#[inline(always)]
fn forest_node_207(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(-1, 1) {
        scan.action_11();
    } else {
        scan.action_6();
    }
    return None;
}

#[inline(always)]
fn forest_node_210(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(0, 1) {
        if scan.foreground(-1, 1) {
            scan.action_4();
        } else {
            scan.action_2();
        }
    } else {
        return forest_node_195(scan);
    }
    return None;
}

#[inline(always)]
fn forest_node_212(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(-1, 1) {
        if scan.foreground(-2, 0) {
            return forest_node_181(scan);
        } else {
            scan.action_11();
        }
    } else {
        scan.action_6();
    }
    return None;
}

#[inline(always)]
fn forest_node_216(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(-1, 1) {
        scan.action_4();
    } else {
        scan.action_6();
    }
    return None;
}

#[inline(always)]
fn forest_node_220(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(-1, 1) {
        return forest_node_221(scan);
    } else {
        scan.action_6();
    }
    return None;
}

#[inline(always)]
fn forest_node_221(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(-1, 0) {
        scan.action_4();
    } else {
        if scan.foreground(-2, 0) {
            scan.action_4();
        } else {
            scan.action_11();
        }
    }
    return None;
}

#[inline(always)]
fn forest_node_226(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(1, 0) {
        if scan.foreground(0, 1) {
            return forest_node_228(scan);
        } else {
            return forest_node_177(scan);
        }
    } else {
        return forest_node_194(scan);
    }
}

#[inline(always)]
fn forest_node_228(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(1, -1) {
        return forest_node_206(scan);
    } else {
        return forest_node_191(scan);
    }
}

#[inline(always)]
fn forest_node_229(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(-1, 1) {
        if scan.foreground(-2, 0) {
            return forest_node_190(scan);
        } else {
            scan.action_11();
        }
    } else {
        scan.action_6();
    }
    return None;
}

#[inline(always)]
fn forest_node_233(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(1, -1) {
        if scan.foreground(-1, 1) {
            return forest_node_235(scan);
        } else {
            return forest_node_180(scan);
        }
    } else {
        return forest_node_191(scan);
    }
}

#[inline(always)]
fn forest_node_235(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(-2, -1) {
        return forest_node_221(scan);
    } else {
        scan.action_11();
    }
    return None;
}

#[inline(always)]
fn forest_node_248(scan: &mut Scan<'_>) -> Option<Forest> {
    if scan.foreground(1, -1) {
        if scan.foreground(-1, 1) {
            if scan.foreground(-1, -2) {
                return forest_node_235(scan);
            } else {
                scan.action_11();
            }
        } else {
            return forest_node_189(scan);
        }
    } else {
        return forest_node_191(scan);
    }
    return None;
}

fn forest_tree_0(scan: &mut Scan<'_>) -> Option<Forest> {
    scan.column += 2;
    if scan.column >= scan.width as isize - 2 {
        return Some(if scan.column > scan.width as isize - 2 {
            Forest::Break00
        } else {
            Forest::Break10
        });
    }
    if scan.foreground(0, 0) {
        return forest_node_1(scan);
    } else {
        return forest_node_8(scan);
    }
}

fn forest_tree_1(scan: &mut Scan<'_>) -> Option<Forest> {
    scan.column += 2;
    if scan.column >= scan.width as isize - 2 {
        return Some(if scan.column > scan.width as isize - 2 {
            Forest::Break01
        } else {
            Forest::Break11
        });
    }
    if scan.foreground(0, 0) {
        return forest_node_13(scan);
    } else {
        return forest_node_8(scan);
    }
}

fn forest_tree_2(scan: &mut Scan<'_>) -> Option<Forest> {
    scan.column += 2;
    if scan.column >= scan.width as isize - 2 {
        return Some(if scan.column > scan.width as isize - 2 {
            Forest::Break02
        } else {
            Forest::Break12
        });
    }
    if scan.foreground(0, 0) {
        return forest_node_27(scan);
    } else {
        if scan.foreground(1, 0) {
            if scan.foreground(0, 1) {
                return forest_node_44(scan);
            } else {
                scan.action_6();
                return Some(Forest::Tree7);
            }
        } else {
            return forest_node_11(scan);
        }
    }
}

fn forest_tree_3(scan: &mut Scan<'_>) -> Option<Forest> {
    scan.column += 2;
    if scan.column >= scan.width as isize - 2 {
        return Some(if scan.column > scan.width as isize - 2 {
            Forest::Break03
        } else {
            Forest::Break13
        });
    }
    if scan.foreground(0, 0) {
        if scan.foreground(-1, 1) {
            scan.action_11();
            return Some(Forest::Tree11);
        } else {
            if scan.foreground(0, 1) {
                return forest_node_50(scan);
            } else {
                scan.action_6();
                return Some(Forest::Tree12);
            }
        }
    } else {
        if scan.foreground(1, 0) {
            if scan.foreground(0, 1) {
                if scan.foreground(-1, 1) {
                    scan.action_11();
                    return Some(Forest::Tree6);
                } else {
                    return forest_node_50(scan);
                }
            } else {
                scan.action_6();
                return Some(Forest::Tree7);
            }
        } else {
            return forest_node_54(scan);
        }
    }
}

fn forest_tree_4(scan: &mut Scan<'_>) -> Option<Forest> {
    scan.column += 2;
    if scan.column >= scan.width as isize - 2 {
        return Some(if scan.column > scan.width as isize - 2 {
            Forest::Break03
        } else {
            Forest::Break14
        });
    }
    if scan.foreground(0, 0) {
        if scan.foreground(-1, 1) {
            if scan.foreground(-2, 0) {
                return forest_node_59(scan);
            } else {
                scan.action_11();
                return Some(Forest::Tree11);
            }
        } else {
            if scan.foreground(0, 1) {
                return forest_node_61(scan);
            } else {
                scan.action_6();
                return Some(Forest::Tree12);
            }
        }
    } else {
        if scan.foreground(1, 0) {
            if scan.foreground(0, 1) {
                if scan.foreground(-1, 1) {
                    if scan.foreground(-2, 0) {
                        return forest_node_69(scan);
                    } else {
                        scan.action_11();
                        return Some(Forest::Tree6);
                    }
                } else {
                    return forest_node_61(scan);
                }
            } else {
                scan.action_6();
                return Some(Forest::Tree7);
            }
        } else {
            return forest_node_54(scan);
        }
    }
}

fn forest_tree_5(scan: &mut Scan<'_>) -> Option<Forest> {
    scan.column += 2;
    if scan.column >= scan.width as isize - 2 {
        return Some(if scan.column > scan.width as isize - 2 {
            Forest::Break03
        } else {
            Forest::Break15
        });
    }
    if scan.foreground(0, 0) {
        if scan.foreground(-1, 1) {
            scan.action_4();
            return Some(Forest::Tree11);
        } else {
            if scan.foreground(0, 1) {
                return forest_node_72(scan);
            } else {
                scan.action_6();
                return Some(Forest::Tree12);
            }
        }
    } else {
        if scan.foreground(1, 0) {
            if scan.foreground(0, 1) {
                if scan.foreground(-1, 1) {
                    scan.action_4();
                    return Some(Forest::Tree6);
                } else {
                    return forest_node_72(scan);
                }
            } else {
                scan.action_6();
                return Some(Forest::Tree7);
            }
        } else {
            if scan.foreground(0, 1) {
                if scan.foreground(-1, 1) {
                    scan.action_4();
                    return Some(Forest::Tree6);
                } else {
                    if scan.foreground(-1, 2) {
                        return forest_node_5(scan);
                    } else {
                        scan.action_4();
                        return Some(Forest::Tree4);
                    }
                }
            } else {
                return forest_node_12(scan);
            }
        }
    }
}

fn forest_tree_6(scan: &mut Scan<'_>) -> Option<Forest> {
    scan.column += 2;
    if scan.column >= scan.width as isize - 2 {
        return Some(if scan.column > scan.width as isize - 2 {
            Forest::Break03
        } else {
            Forest::Break16
        });
    }
    if scan.foreground(0, 0) {
        return forest_node_80(scan);
    } else {
        if scan.foreground(1, 0) {
            if scan.foreground(0, 1) {
                return forest_node_90(scan);
            } else {
                scan.action_6();
                return Some(Forest::Tree7);
            }
        } else {
            return forest_node_11(scan);
        }
    }
}

fn forest_tree_7(scan: &mut Scan<'_>) -> Option<Forest> {
    scan.column += 2;
    if scan.column >= scan.width as isize - 2 {
        return Some(if scan.column > scan.width as isize - 2 {
            Forest::Break04
        } else {
            Forest::Break17
        });
    }
    if scan.foreground(0, 0) {
        if scan.foreground(1, -1) {
            return forest_node_27(scan);
        } else {
            return forest_node_13(scan);
        }
    } else {
        return forest_node_94(scan);
    }
}

fn forest_tree_8(scan: &mut Scan<'_>) -> Option<Forest> {
    scan.column += 2;
    if scan.column >= scan.width as isize - 2 {
        return Some(if scan.column > scan.width as isize - 2 {
            Forest::Break03
        } else {
            Forest::Break18
        });
    }
    if scan.foreground(0, 0) {
        if scan.foreground(-1, 1) {
            if scan.foreground(-2, 0) {
                if scan.foreground(-1, -2) {
                    return forest_node_59(scan);
                } else {
                    scan.action_11();
                    return Some(Forest::Tree11);
                }
            } else {
                scan.action_11();
                return Some(Forest::Tree11);
            }
        } else {
            if scan.foreground(0, 1) {
                return forest_node_102(scan);
            } else {
                scan.action_6();
                return Some(Forest::Tree12);
            }
        }
    } else {
        if scan.foreground(1, 0) {
            if scan.foreground(0, 1) {
                if scan.foreground(-1, 1) {
                    if scan.foreground(-2, 0) {
                        if scan.foreground(-1, -2) {
                            return forest_node_69(scan);
                        } else {
                            scan.action_11();
                            return Some(Forest::Tree6);
                        }
                    } else {
                        scan.action_11();
                        return Some(Forest::Tree6);
                    }
                } else {
                    return forest_node_102(scan);
                }
            } else {
                scan.action_6();
                return Some(Forest::Tree7);
            }
        } else {
            return forest_node_54(scan);
        }
    }
}

fn forest_tree_9(scan: &mut Scan<'_>) -> Option<Forest> {
    scan.column += 2;
    if scan.column >= scan.width as isize - 2 {
        return Some(if scan.column > scan.width as isize - 2 {
            Forest::Break05
        } else {
            Forest::Break19
        });
    }
    if scan.foreground(0, 0) {
        if scan.foreground(1, -1) {
            if scan.foreground(-1, 1) {
                scan.action_11();
                return Some(Forest::Tree11);
            } else {
                if scan.foreground(0, 1) {
                    return forest_node_45(scan);
                } else {
                    return forest_node_41(scan);
                }
            }
        } else {
            return forest_node_1(scan);
        }
    } else {
        return forest_node_94(scan);
    }
}

fn forest_tree_10(scan: &mut Scan<'_>) -> Option<Forest> {
    scan.column += 2;
    if scan.column >= scan.width as isize - 2 {
        return Some(if scan.column > scan.width as isize - 2 {
            Forest::Break06
        } else {
            Forest::Break110
        });
    }
    if scan.foreground(0, 0) {
        if scan.foreground(1, -1) {
            if scan.foreground(-1, 1) {
                return forest_node_116(scan);
            } else {
                if scan.foreground(0, 1) {
                    return forest_node_118(scan);
                } else {
                    if scan.foreground(-1, 0) {
                        return forest_node_126(scan);
                    } else {
                        scan.action_6();
                        return Some(Forest::Tree9);
                    }
                }
            }
        } else {
            return forest_node_1(scan);
        }
    } else {
        if scan.foreground(1, 0) {
            if scan.foreground(0, 1) {
                if scan.foreground(1, -1) {
                    if scan.foreground(-1, 1) {
                        return forest_node_131(scan);
                    } else {
                        return forest_node_118(scan);
                    }
                } else {
                    return forest_node_10(scan);
                }
            } else {
                return forest_node_97(scan);
            }
        } else {
            return forest_node_11(scan);
        }
    }
}

fn forest_tree_11(scan: &mut Scan<'_>) -> Option<Forest> {
    scan.column += 2;
    if scan.column >= scan.width as isize - 2 {
        return Some(if scan.column > scan.width as isize - 2 {
            Forest::Break07
        } else {
            Forest::Break111
        });
    }
    if scan.foreground(0, 0) {
        if scan.foreground(0, -1) {
            return forest_node_80(scan);
        } else {
            if scan.foreground(1, -1) {
                return forest_node_80(scan);
            } else {
                if scan.foreground(-1, 1) {
                    if scan.foreground(-1, 0) {
                        scan.action_4();
                        return Some(Forest::Tree11);
                    } else {
                        return forest_node_16(scan);
                    }
                } else {
                    if scan.foreground(0, 1) {
                        if scan.foreground(-1, 2) {
                            if scan.foreground(-1, 0) {
                                return forest_node_5(scan);
                            } else {
                                return forest_node_21(scan);
                            }
                        } else {
                            if scan.foreground(-1, 0) {
                                scan.action_4();
                                return Some(Forest::Tree4);
                            } else {
                                scan.action_3();
                                return Some(Forest::Tree3);
                            }
                        }
                    } else {
                        if scan.foreground(-1, 0) {
                            scan.action_4();
                            return Some(Forest::Tree10);
                        } else {
                            scan.action_3();
                            return Some(Forest::Tree9);
                        }
                    }
                }
            }
        }
    } else {
        if scan.foreground(1, 0) {
            if scan.foreground(0, 1) {
                if scan.foreground(0, -1) {
                    return forest_node_90(scan);
                } else {
                    if scan.foreground(1, -1) {
                        if scan.foreground(-1, 1) {
                            return forest_node_91(scan);
                        } else {
                            if scan.foreground(-1, 2) {
                                return forest_node_85(scan);
                            } else {
                                if scan.foreground(-1, 0) {
                                    scan.action_4();
                                    return Some(Forest::Tree4);
                                } else {
                                    scan.action_6();
                                    return Some(Forest::Tree3);
                                }
                            }
                        }
                    } else {
                        return forest_node_10(scan);
                    }
                }
            } else {
                if scan.foreground(1, -1) {
                    scan.action_6();
                    return Some(Forest::Tree7);
                } else {
                    if scan.foreground(0, -1) {
                        scan.action_6();
                        return Some(Forest::Tree7);
                    } else {
                        scan.action_2();
                        return Some(Forest::Tree7);
                    }
                }
            }
        } else {
            return forest_node_11(scan);
        }
    }
}

fn forest_tree_12(scan: &mut Scan<'_>) -> Option<Forest> {
    scan.column += 2;
    if scan.column >= scan.width as isize - 2 {
        return Some(if scan.column > scan.width as isize - 2 {
            Forest::Break08
        } else {
            Forest::Break112
        });
    }
    if scan.foreground(0, 0) {
        if scan.foreground(1, -1) {
            if scan.foreground(-1, 1) {
                if scan.foreground(-1, -2) {
                    return forest_node_116(scan);
                } else {
                    scan.action_11();
                    return Some(Forest::Tree11);
                }
            } else {
                if scan.foreground(0, 1) {
                    return forest_node_154(scan);
                } else {
                    if scan.foreground(-1, 0) {
                        if scan.foreground(-1, -2) {
                            return forest_node_126(scan);
                        } else {
                            scan.action_11();
                            return Some(Forest::Tree10);
                        }
                    } else {
                        scan.action_6();
                        return Some(Forest::Tree9);
                    }
                }
            }
        } else {
            return forest_node_1(scan);
        }
    } else {
        if scan.foreground(1, 0) {
            if scan.foreground(0, 1) {
                if scan.foreground(1, -1) {
                    if scan.foreground(-1, 1) {
                        if scan.foreground(-1, -2) {
                            return forest_node_131(scan);
                        } else {
                            scan.action_11();
                            return Some(Forest::Tree6);
                        }
                    } else {
                        return forest_node_154(scan);
                    }
                } else {
                    return forest_node_10(scan);
                }
            } else {
                return forest_node_97(scan);
            }
        } else {
            return forest_node_11(scan);
        }
    }
}

pub(super) fn run_forest(scan: &mut Scan<'_>) {
    let mut state = Forest::Tree0;
    loop {
        let next = match state {
            Forest::Tree0 => forest_tree_0(scan),
            Forest::Tree1 => forest_tree_1(scan),
            Forest::Tree2 => forest_tree_2(scan),
            Forest::Tree3 => forest_tree_3(scan),
            Forest::Tree4 => forest_tree_4(scan),
            Forest::Tree5 => forest_tree_5(scan),
            Forest::Tree6 => forest_tree_6(scan),
            Forest::Tree7 => forest_tree_7(scan),
            Forest::Tree8 => forest_tree_8(scan),
            Forest::Tree9 => forest_tree_9(scan),
            Forest::Tree10 => forest_tree_10(scan),
            Forest::Tree11 => forest_tree_11(scan),
            Forest::Tree12 => forest_tree_12(scan),
            Forest::Break00 => {
                if scan.foreground(0, 0) {
                    match forest_node_168(scan) {
                        Some(next) => state = next,
                        None => return,
                    }
                    continue;
                } else {
                    match forest_node_169(scan) {
                        Some(next) => state = next,
                        None => return,
                    }
                    continue;
                }
            }
            Forest::Break01 => {
                if scan.foreground(0, 0) {
                    match forest_node_170(scan) {
                        Some(next) => state = next,
                        None => return,
                    }
                    continue;
                } else {
                    match forest_node_169(scan) {
                        Some(next) => state = next,
                        None => return,
                    }
                    continue;
                }
            }
            Forest::Break02 => {
                if scan.foreground(0, 0) {
                    match forest_node_172(scan) {
                        Some(next) => state = next,
                        None => return,
                    }
                    continue;
                } else {
                    match forest_node_174(scan) {
                        Some(next) => state = next,
                        None => return,
                    }
                    continue;
                }
            }
            Forest::Break03 => {
                if scan.foreground(0, 0) {
                    scan.action_6();
                } else {
                    match forest_node_174(scan) {
                        Some(next) => state = next,
                        None => return,
                    }
                    continue;
                }
                return;
            }
            Forest::Break04 => {
                if scan.foreground(0, 0) {
                    if scan.foreground(1, -1) {
                        match forest_node_172(scan) {
                            Some(next) => state = next,
                            None => return,
                        }
                        continue;
                    } else {
                        match forest_node_170(scan) {
                            Some(next) => state = next,
                            None => return,
                        }
                        continue;
                    }
                } else {
                    match forest_node_176(scan) {
                        Some(next) => state = next,
                        None => return,
                    }
                    continue;
                }
            }
            Forest::Break05 => {
                if scan.foreground(0, 0) {
                    if scan.foreground(1, -1) {
                        match forest_node_173(scan) {
                            Some(next) => state = next,
                            None => return,
                        }
                        continue;
                    } else {
                        match forest_node_168(scan) {
                            Some(next) => state = next,
                            None => return,
                        }
                        continue;
                    }
                } else {
                    match forest_node_176(scan) {
                        Some(next) => state = next,
                        None => return,
                    }
                    continue;
                }
            }
            Forest::Break06 => {
                if scan.foreground(0, 0) {
                    if scan.foreground(1, -1) {
                        match forest_node_180(scan) {
                            Some(next) => state = next,
                            None => return,
                        }
                        continue;
                    } else {
                        match forest_node_168(scan) {
                            Some(next) => state = next,
                            None => return,
                        }
                        continue;
                    }
                } else {
                    match forest_node_176(scan) {
                        Some(next) => state = next,
                        None => return,
                    }
                    continue;
                }
            }
            Forest::Break07 => {
                if scan.foreground(0, 0) {
                    if scan.foreground(0, -1) {
                        scan.action_6();
                    } else {
                        if scan.foreground(1, -1) {
                            scan.action_6();
                        } else {
                            match forest_node_184(scan) {
                                Some(next) => state = next,
                                None => return,
                            }
                            continue;
                        }
                    }
                } else {
                    if scan.foreground(1, 0) {
                        match forest_node_186(scan) {
                            Some(next) => state = next,
                            None => return,
                        }
                        continue;
                    } else {
                        scan.action_1();
                    }
                }
                return;
            }
            Forest::Break08 => {
                if scan.foreground(0, 0) {
                    if scan.foreground(1, -1) {
                        match forest_node_189(scan) {
                            Some(next) => state = next,
                            None => return,
                        }
                        continue;
                    } else {
                        match forest_node_168(scan) {
                            Some(next) => state = next,
                            None => return,
                        }
                        continue;
                    }
                } else {
                    match forest_node_176(scan) {
                        Some(next) => state = next,
                        None => return,
                    }
                    continue;
                }
            }
            Forest::Break10 => {
                if scan.foreground(0, 0) {
                    match forest_node_191(scan) {
                        Some(next) => state = next,
                        None => return,
                    }
                    continue;
                } else {
                    match forest_node_192(scan) {
                        Some(next) => state = next,
                        None => return,
                    }
                    continue;
                }
            }
            Forest::Break11 => {
                if scan.foreground(0, 0) {
                    match forest_node_196(scan) {
                        Some(next) => state = next,
                        None => return,
                    }
                    continue;
                } else {
                    match forest_node_192(scan) {
                        Some(next) => state = next,
                        None => return,
                    }
                    continue;
                }
            }
            Forest::Break12 => {
                if scan.foreground(0, 0) {
                    match forest_node_200(scan) {
                        Some(next) => state = next,
                        None => return,
                    }
                    continue;
                } else {
                    if scan.foreground(1, 0) {
                        if scan.foreground(0, 1) {
                            match forest_node_206(scan) {
                                Some(next) => state = next,
                                None => return,
                            }
                            continue;
                        } else {
                            scan.action_6();
                        }
                    } else {
                        match forest_node_194(scan) {
                            Some(next) => state = next,
                            None => return,
                        }
                        continue;
                    }
                }
                return;
            }
            Forest::Break13 => {
                if scan.foreground(0, 0) {
                    match forest_node_207(scan) {
                        Some(next) => state = next,
                        None => return,
                    }
                    continue;
                } else {
                    if scan.foreground(1, 0) {
                        if scan.foreground(0, 1) {
                            match forest_node_207(scan) {
                                Some(next) => state = next,
                                None => return,
                            }
                            continue;
                        } else {
                            scan.action_6();
                        }
                    } else {
                        match forest_node_210(scan) {
                            Some(next) => state = next,
                            None => return,
                        }
                        continue;
                    }
                }
                return;
            }
            Forest::Break14 => {
                if scan.foreground(0, 0) {
                    match forest_node_212(scan) {
                        Some(next) => state = next,
                        None => return,
                    }
                    continue;
                } else {
                    if scan.foreground(1, 0) {
                        if scan.foreground(0, 1) {
                            match forest_node_212(scan) {
                                Some(next) => state = next,
                                None => return,
                            }
                            continue;
                        } else {
                            scan.action_6();
                        }
                    } else {
                        match forest_node_210(scan) {
                            Some(next) => state = next,
                            None => return,
                        }
                        continue;
                    }
                }
                return;
            }
            Forest::Break15 => {
                if scan.foreground(0, 0) {
                    match forest_node_216(scan) {
                        Some(next) => state = next,
                        None => return,
                    }
                    continue;
                } else {
                    if scan.foreground(1, 0) {
                        if scan.foreground(0, 1) {
                            match forest_node_216(scan) {
                                Some(next) => state = next,
                                None => return,
                            }
                            continue;
                        } else {
                            scan.action_6();
                        }
                    } else {
                        if scan.foreground(0, 1) {
                            scan.action_4();
                        } else {
                            match forest_node_195(scan) {
                                Some(next) => state = next,
                                None => return,
                            }
                            continue;
                        }
                    }
                }
                return;
            }
            Forest::Break16 => {
                if scan.foreground(0, 0) {
                    match forest_node_220(scan) {
                        Some(next) => state = next,
                        None => return,
                    }
                    continue;
                } else {
                    if scan.foreground(1, 0) {
                        if scan.foreground(0, 1) {
                            match forest_node_220(scan) {
                                Some(next) => state = next,
                                None => return,
                            }
                            continue;
                        } else {
                            scan.action_6();
                        }
                    } else {
                        match forest_node_194(scan) {
                            Some(next) => state = next,
                            None => return,
                        }
                        continue;
                    }
                }
                return;
            }
            Forest::Break17 => {
                if scan.foreground(0, 0) {
                    if scan.foreground(1, -1) {
                        match forest_node_200(scan) {
                            Some(next) => state = next,
                            None => return,
                        }
                        continue;
                    } else {
                        match forest_node_196(scan) {
                            Some(next) => state = next,
                            None => return,
                        }
                        continue;
                    }
                } else {
                    match forest_node_226(scan) {
                        Some(next) => state = next,
                        None => return,
                    }
                    continue;
                }
            }
            Forest::Break18 => {
                if scan.foreground(0, 0) {
                    match forest_node_229(scan) {
                        Some(next) => state = next,
                        None => return,
                    }
                    continue;
                } else {
                    if scan.foreground(1, 0) {
                        if scan.foreground(0, 1) {
                            match forest_node_229(scan) {
                                Some(next) => state = next,
                                None => return,
                            }
                            continue;
                        } else {
                            scan.action_6();
                        }
                    } else {
                        match forest_node_210(scan) {
                            Some(next) => state = next,
                            None => return,
                        }
                        continue;
                    }
                }
                return;
            }
            Forest::Break19 => {
                if scan.foreground(0, 0) {
                    match forest_node_228(scan) {
                        Some(next) => state = next,
                        None => return,
                    }
                    continue;
                } else {
                    match forest_node_226(scan) {
                        Some(next) => state = next,
                        None => return,
                    }
                    continue;
                }
            }
            Forest::Break110 => {
                if scan.foreground(0, 0) {
                    match forest_node_233(scan) {
                        Some(next) => state = next,
                        None => return,
                    }
                    continue;
                } else {
                    if scan.foreground(1, 0) {
                        if scan.foreground(0, 1) {
                            match forest_node_233(scan) {
                                Some(next) => state = next,
                                None => return,
                            }
                            continue;
                        } else {
                            match forest_node_177(scan) {
                                Some(next) => state = next,
                                None => return,
                            }
                            continue;
                        }
                    } else {
                        match forest_node_194(scan) {
                            Some(next) => state = next,
                            None => return,
                        }
                        continue;
                    }
                }
            }
            Forest::Break111 => {
                if scan.foreground(0, 0) {
                    if scan.foreground(0, -1) {
                        match forest_node_220(scan) {
                            Some(next) => state = next,
                            None => return,
                        }
                        continue;
                    } else {
                        if scan.foreground(1, -1) {
                            match forest_node_220(scan) {
                                Some(next) => state = next,
                                None => return,
                            }
                            continue;
                        } else {
                            if scan.foreground(-1, 1) {
                                if scan.foreground(-1, 0) {
                                    scan.action_4();
                                } else {
                                    match forest_node_199(scan) {
                                        Some(next) => state = next,
                                        None => return,
                                    }
                                    continue;
                                }
                            } else {
                                match forest_node_184(scan) {
                                    Some(next) => state = next,
                                    None => return,
                                }
                                continue;
                            }
                        }
                    }
                } else {
                    if scan.foreground(1, 0) {
                        if scan.foreground(0, 1) {
                            if scan.foreground(0, -1) {
                                match forest_node_220(scan) {
                                    Some(next) => state = next,
                                    None => return,
                                }
                                continue;
                            } else {
                                if scan.foreground(1, -1) {
                                    if scan.foreground(-1, 1) {
                                        match forest_node_221(scan) {
                                            Some(next) => state = next,
                                            None => return,
                                        }
                                        continue;
                                    } else {
                                        if scan.foreground(-1, 0) {
                                            scan.action_4();
                                        } else {
                                            scan.action_6();
                                        }
                                    }
                                } else {
                                    match forest_node_191(scan) {
                                        Some(next) => state = next,
                                        None => return,
                                    }
                                    continue;
                                }
                            }
                        } else {
                            match forest_node_186(scan) {
                                Some(next) => state = next,
                                None => return,
                            }
                            continue;
                        }
                    } else {
                        match forest_node_194(scan) {
                            Some(next) => state = next,
                            None => return,
                        }
                        continue;
                    }
                }
                return;
            }
            Forest::Break112 => {
                if scan.foreground(0, 0) {
                    match forest_node_248(scan) {
                        Some(next) => state = next,
                        None => return,
                    }
                    continue;
                } else {
                    if scan.foreground(1, 0) {
                        if scan.foreground(0, 1) {
                            match forest_node_248(scan) {
                                Some(next) => state = next,
                                None => return,
                            }
                            continue;
                        } else {
                            match forest_node_177(scan) {
                                Some(next) => state = next,
                                None => return,
                            }
                            continue;
                        }
                    } else {
                        match forest_node_194(scan) {
                            Some(next) => state = next,
                            None => return,
                        }
                        continue;
                    }
                }
            }
        };
        state = match next {
            Some(next) => next,
            None => return,
        };
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FirstForest {
    Tree0,
    Tree1,
    Tree2,
    Break00,
    Break01,
    Break02,
    Break10,
    Break11,
    Break12,
}

#[inline(always)]
fn first_node_253(scan: &mut Scan<'_>) -> Option<FirstForest> {
    if scan.foreground(0, 1) {
        scan.action_2();
        return Some(FirstForest::Tree1);
    } else {
        scan.action_2();
        return Some(FirstForest::Tree2);
    }
}

#[inline(always)]
fn first_node_255(scan: &mut Scan<'_>) -> Option<FirstForest> {
    if scan.foreground(0, 1) {
        scan.action_2();
        return Some(FirstForest::Tree1);
    } else {
        if scan.foreground(1, 1) {
            scan.action_2();
            return Some(FirstForest::Tree1);
        } else {
            scan.action_1();
            return Some(FirstForest::Tree0);
        }
    }
}

#[inline(always)]
fn first_node_257(scan: &mut Scan<'_>) -> Option<FirstForest> {
    if scan.foreground(0, 1) {
        scan.action_6();
        return Some(FirstForest::Tree1);
    } else {
        scan.action_6();
        return Some(FirstForest::Tree2);
    }
}

#[inline(always)]
fn first_node_266(scan: &mut Scan<'_>) -> Option<FirstForest> {
    if scan.foreground(1, -1) {
        scan.action_6();
    } else {
        scan.action_2();
    }
    return None;
}

#[inline(always)]
fn first_node_268(scan: &mut Scan<'_>) -> Option<FirstForest> {
    if scan.foreground(0, 1) {
        scan.action_2();
    } else {
        scan.action_2();
    }
    return None;
}

#[inline(always)]
fn first_node_270(scan: &mut Scan<'_>) -> Option<FirstForest> {
    if scan.foreground(0, 1) {
        scan.action_2();
    } else {
        if scan.foreground(1, 1) {
            scan.action_2();
        } else {
            scan.action_1();
        }
    }
    return None;
}

#[inline(always)]
fn first_node_272(scan: &mut Scan<'_>) -> Option<FirstForest> {
    if scan.foreground(0, 1) {
        scan.action_6();
    } else {
        scan.action_6();
    }
    return None;
}

fn first_tree_0(scan: &mut Scan<'_>) -> Option<FirstForest> {
    scan.column += 2;
    if scan.column >= scan.width as isize - 2 {
        return Some(if scan.column > scan.width as isize - 2 {
            FirstForest::Break00
        } else {
            FirstForest::Break10
        });
    }
    if scan.foreground(0, 0) {
        return first_node_253(scan);
    } else {
        if scan.foreground(1, 0) {
            return first_node_253(scan);
        } else {
            return first_node_255(scan);
        }
    }
}

fn first_tree_1(scan: &mut Scan<'_>) -> Option<FirstForest> {
    scan.column += 2;
    if scan.column >= scan.width as isize - 2 {
        return Some(if scan.column > scan.width as isize - 2 {
            FirstForest::Break01
        } else {
            FirstForest::Break11
        });
    }
    if scan.foreground(0, 0) {
        return first_node_257(scan);
    } else {
        if scan.foreground(1, 0) {
            return first_node_257(scan);
        } else {
            return first_node_255(scan);
        }
    }
}

fn first_tree_2(scan: &mut Scan<'_>) -> Option<FirstForest> {
    scan.column += 2;
    if scan.column >= scan.width as isize - 2 {
        return Some(if scan.column > scan.width as isize - 2 {
            FirstForest::Break02
        } else {
            FirstForest::Break12
        });
    }
    if scan.foreground(0, 0) {
        if scan.foreground(1, -1) {
            return first_node_257(scan);
        } else {
            return first_node_253(scan);
        }
    } else {
        if scan.foreground(1, 0) {
            if scan.foreground(0, 1) {
                if scan.foreground(1, -1) {
                    scan.action_6();
                    return Some(FirstForest::Tree1);
                } else {
                    scan.action_2();
                    return Some(FirstForest::Tree1);
                }
            } else {
                if scan.foreground(1, -1) {
                    scan.action_6();
                    return Some(FirstForest::Tree2);
                } else {
                    scan.action_2();
                    return Some(FirstForest::Tree2);
                }
            }
        } else {
            return first_node_255(scan);
        }
    }
}

pub(super) fn run_firstline(scan: &mut Scan<'_>) {
    let mut state = FirstForest::Tree0;
    loop {
        let next = match state {
            FirstForest::Tree0 => first_tree_0(scan),
            FirstForest::Tree1 => first_tree_1(scan),
            FirstForest::Tree2 => first_tree_2(scan),
            FirstForest::Break00 => {
                if scan.foreground(0, 0) {
                    scan.action_2();
                } else {
                    if scan.foreground(1, 0) {
                        scan.action_2();
                    } else {
                        scan.action_1();
                    }
                }
                return;
            }
            FirstForest::Break01 => {
                if scan.foreground(0, 0) {
                    scan.action_6();
                } else {
                    if scan.foreground(1, 0) {
                        scan.action_6();
                    } else {
                        scan.action_1();
                    }
                }
                return;
            }
            FirstForest::Break02 => {
                if scan.foreground(0, 0) {
                    match first_node_266(scan) {
                        Some(next) => state = next,
                        None => return,
                    }
                    continue;
                } else {
                    if scan.foreground(1, 0) {
                        match first_node_266(scan) {
                            Some(next) => state = next,
                            None => return,
                        }
                        continue;
                    } else {
                        scan.action_1();
                    }
                }
                return;
            }
            FirstForest::Break10 => {
                if scan.foreground(0, 0) {
                    match first_node_268(scan) {
                        Some(next) => state = next,
                        None => return,
                    }
                    continue;
                } else {
                    if scan.foreground(1, 0) {
                        match first_node_268(scan) {
                            Some(next) => state = next,
                            None => return,
                        }
                        continue;
                    } else {
                        match first_node_270(scan) {
                            Some(next) => state = next,
                            None => return,
                        }
                        continue;
                    }
                }
            }
            FirstForest::Break11 => {
                if scan.foreground(0, 0) {
                    match first_node_272(scan) {
                        Some(next) => state = next,
                        None => return,
                    }
                    continue;
                } else {
                    if scan.foreground(1, 0) {
                        match first_node_272(scan) {
                            Some(next) => state = next,
                            None => return,
                        }
                        continue;
                    } else {
                        match first_node_270(scan) {
                            Some(next) => state = next,
                            None => return,
                        }
                        continue;
                    }
                }
            }
            FirstForest::Break12 => {
                if scan.foreground(0, 0) {
                    if scan.foreground(1, -1) {
                        match first_node_272(scan) {
                            Some(next) => state = next,
                            None => return,
                        }
                        continue;
                    } else {
                        match first_node_268(scan) {
                            Some(next) => state = next,
                            None => return,
                        }
                        continue;
                    }
                } else {
                    if scan.foreground(1, 0) {
                        if scan.foreground(0, 1) {
                            match first_node_266(scan) {
                                Some(next) => state = next,
                                None => return,
                            }
                            continue;
                        } else {
                            match first_node_266(scan) {
                                Some(next) => state = next,
                                None => return,
                            }
                            continue;
                        }
                    } else {
                        match first_node_270(scan) {
                            Some(next) => state = next,
                            None => return,
                        }
                        continue;
                    }
                }
            }
        };
        state = match next {
            Some(next) => next,
            None => return,
        };
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LastForest {
    Tree0,
    Tree1,
    Tree2,
    Tree3,
    Tree4,
    Tree5,
    Tree6,
    Tree7,
    Break00,
    Break01,
    Break02,
    Break03,
    Break10,
    Break11,
    Break12,
    Break13,
    Break14,
    Break15,
    Break16,
    Break17,
}

#[inline(always)]
fn last_node_277(scan: &mut Scan<'_>) -> Option<LastForest> {
    if scan.foreground(-1, 2) {
        if scan.foreground(-1, 0) {
            return last_node_279(scan);
        } else {
            scan.action_5();
            return Some(LastForest::Tree4);
        }
    } else {
        if scan.foreground(-1, 0) {
            scan.action_4();
            return Some(LastForest::Tree3);
        } else {
            scan.action_2();
            return Some(LastForest::Tree2);
        }
    }
}

#[inline(always)]
fn last_node_279(scan: &mut Scan<'_>) -> Option<LastForest> {
    if scan.foreground(-2, 1) {
        scan.action_5();
        return Some(LastForest::Tree4);
    } else {
        scan.action_10();
        return Some(LastForest::Tree4);
    }
}

#[inline(always)]
fn last_node_282(scan: &mut Scan<'_>) -> Option<LastForest> {
    if scan.foreground(0, 1) {
        if scan.foreground(-1, 1) {
            scan.action_4();
            return Some(LastForest::Tree5);
        } else {
            return last_node_277(scan);
        }
    } else {
        scan.action_1();
        return Some(LastForest::Tree1);
    }
}

#[inline(always)]
fn last_node_287(scan: &mut Scan<'_>) -> Option<LastForest> {
    if scan.foreground(-2, 0) {
        scan.action_4();
        return Some(LastForest::Tree6);
    } else {
        scan.action_7();
        return Some(LastForest::Tree6);
    }
}

#[inline(always)]
fn last_node_292(scan: &mut Scan<'_>) -> Option<LastForest> {
    if scan.foreground(-2, 1) {
        if scan.foreground(-2, 0) {
            scan.action_5();
            return Some(LastForest::Tree4);
        } else {
            scan.action_8();
            return Some(LastForest::Tree4);
        }
    } else {
        scan.action_8();
        return Some(LastForest::Tree4);
    }
}

#[inline(always)]
fn last_node_301(scan: &mut Scan<'_>) -> Option<LastForest> {
    if scan.foreground(0, 1) {
        if scan.foreground(-1, 1) {
            scan.action_4();
            return Some(LastForest::Tree5);
        } else {
            if scan.foreground(-1, 2) {
                scan.action_5();
                return Some(LastForest::Tree4);
            } else {
                scan.action_2();
                return Some(LastForest::Tree2);
            }
        }
    } else {
        scan.action_1();
        return Some(LastForest::Tree1);
    }
}

#[inline(always)]
fn last_node_306(scan: &mut Scan<'_>) -> Option<LastForest> {
    if scan.foreground(-2, -1) {
        scan.action_4();
        return Some(LastForest::Tree6);
    } else {
        scan.action_7();
        return Some(LastForest::Tree6);
    }
}

#[inline(always)]
fn last_node_311(scan: &mut Scan<'_>) -> Option<LastForest> {
    if scan.foreground(-2, -1) {
        scan.action_5();
        return Some(LastForest::Tree4);
    } else {
        scan.action_12();
        return Some(LastForest::Tree4);
    }
}

#[inline(always)]
fn last_node_319(scan: &mut Scan<'_>) -> Option<LastForest> {
    if scan.foreground(-1, 1) {
        if scan.foreground(-1, 0) {
            scan.action_4();
            return Some(LastForest::Tree6);
        } else {
            if scan.foreground(-2, 0) {
                scan.action_4();
                return Some(LastForest::Tree6);
            } else {
                scan.action_11();
                return Some(LastForest::Tree6);
            }
        }
    } else {
        if scan.foreground(0, 1) {
            if scan.foreground(-1, 2) {
                if scan.foreground(-2, 1) {
                    if scan.foreground(-1, 0) {
                        scan.action_5();
                        return Some(LastForest::Tree4);
                    } else {
                        if scan.foreground(-2, 0) {
                            scan.action_5();
                            return Some(LastForest::Tree4);
                        } else {
                            scan.action_12();
                            return Some(LastForest::Tree4);
                        }
                    }
                } else {
                    scan.action_12();
                    return Some(LastForest::Tree4);
                }
            } else {
                scan.action_6();
                return Some(LastForest::Tree7);
            }
        } else {
            scan.action_6();
            return Some(LastForest::Tree0);
        }
    }
}

#[inline(always)]
fn last_node_343(scan: &mut Scan<'_>) -> Option<LastForest> {
    if scan.foreground(-1, 0) {
        scan.action_4();
    } else {
        scan.action_2();
    }
    return None;
}

#[inline(always)]
fn last_node_344(scan: &mut Scan<'_>) -> Option<LastForest> {
    if scan.foreground(-1, 0) {
        scan.action_4();
    } else {
        if scan.foreground(-1, -1) {
            scan.action_3();
        } else {
            scan.action_2();
        }
    }
    return None;
}

#[inline(always)]
fn last_node_347(scan: &mut Scan<'_>) -> Option<LastForest> {
    if scan.foreground(-1, 0) {
        scan.action_4();
    } else {
        scan.action_3();
    }
    return None;
}

#[inline(always)]
fn last_node_348(scan: &mut Scan<'_>) -> Option<LastForest> {
    if scan.foreground(-1, 1) {
        scan.action_4();
    } else {
        return last_node_343(scan);
    }
    return None;
}

#[inline(always)]
fn last_node_349(scan: &mut Scan<'_>) -> Option<LastForest> {
    if scan.foreground(0, 1) {
        return last_node_348(scan);
    } else {
        scan.action_1();
    }
    return None;
}

#[inline(always)]
fn last_node_353(scan: &mut Scan<'_>) -> Option<LastForest> {
    if scan.foreground(-2, 0) {
        scan.action_4();
    } else {
        scan.action_7();
    }
    return None;
}

#[inline(always)]
fn last_node_355(scan: &mut Scan<'_>) -> Option<LastForest> {
    if scan.foreground(0, 1) {
        if scan.foreground(-1, 1) {
            scan.action_4();
        } else {
            scan.action_2();
        }
    } else {
        scan.action_1();
    }
    return None;
}

#[inline(always)]
fn last_node_359(scan: &mut Scan<'_>) -> Option<LastForest> {
    if scan.foreground(-2, -1) {
        scan.action_4();
    } else {
        scan.action_7();
    }
    return None;
}

#[inline(always)]
fn last_node_362(scan: &mut Scan<'_>) -> Option<LastForest> {
    if scan.foreground(-1, 1) {
        if scan.foreground(-1, 0) {
            scan.action_4();
        } else {
            if scan.foreground(-2, 0) {
                scan.action_4();
            } else {
                scan.action_11();
            }
        }
    } else {
        scan.action_6();
    }
    return None;
}

fn last_tree_0(scan: &mut Scan<'_>) -> Option<LastForest> {
    scan.column += 2;
    if scan.column >= scan.width as isize - 2 {
        return Some(if scan.column > scan.width as isize - 2 {
            LastForest::Break00
        } else {
            LastForest::Break10
        });
    }
    if scan.foreground(0, 0) {
        if scan.foreground(-1, 1) {
            scan.action_4();
            return Some(LastForest::Tree6);
        } else {
            if scan.foreground(0, 1) {
                return last_node_277(scan);
            } else {
                if scan.foreground(-1, 0) {
                    scan.action_4();
                    return Some(LastForest::Tree0);
                } else {
                    scan.action_2();
                    return Some(LastForest::Tree0);
                }
            }
        }
    } else {
        return last_node_282(scan);
    }
}

fn last_tree_1(scan: &mut Scan<'_>) -> Option<LastForest> {
    scan.column += 2;
    if scan.column >= scan.width as isize - 2 {
        return Some(if scan.column > scan.width as isize - 2 {
            LastForest::Break01
        } else {
            LastForest::Break11
        });
    }
    if scan.foreground(0, 0) {
        if scan.foreground(-1, 1) {
            if scan.foreground(-1, 0) {
                scan.action_4();
                return Some(LastForest::Tree6);
            } else {
                if scan.foreground(-1, -1) {
                    return last_node_287(scan);
                } else {
                    scan.action_4();
                    return Some(LastForest::Tree6);
                }
            }
        } else {
            if scan.foreground(0, 1) {
                if scan.foreground(-1, 2) {
                    if scan.foreground(-1, 0) {
                        return last_node_279(scan);
                    } else {
                        if scan.foreground(-1, -1) {
                            return last_node_292(scan);
                        } else {
                            scan.action_5();
                            return Some(LastForest::Tree4);
                        }
                    }
                } else {
                    if scan.foreground(-1, 0) {
                        scan.action_4();
                        return Some(LastForest::Tree3);
                    } else {
                        if scan.foreground(-1, -1) {
                            scan.action_3();
                            return Some(LastForest::Tree2);
                        } else {
                            scan.action_2();
                            return Some(LastForest::Tree2);
                        }
                    }
                }
            } else {
                if scan.foreground(-1, 0) {
                    scan.action_4();
                    return Some(LastForest::Tree0);
                } else {
                    if scan.foreground(-1, -1) {
                        scan.action_3();
                        return Some(LastForest::Tree0);
                    } else {
                        scan.action_2();
                        return Some(LastForest::Tree0);
                    }
                }
            }
        }
    } else {
        return last_node_282(scan);
    }
}

fn last_tree_2(scan: &mut Scan<'_>) -> Option<LastForest> {
    scan.column += 2;
    if scan.column >= scan.width as isize - 2 {
        return Some(if scan.column > scan.width as isize - 2 {
            LastForest::Break02
        } else {
            LastForest::Break12
        });
    }
    if scan.foreground(0, 0) {
        if scan.foreground(-1, 1) {
            scan.action_11();
            return Some(LastForest::Tree6);
        } else {
            if scan.foreground(0, 1) {
                if scan.foreground(-1, 2) {
                    scan.action_12();
                    return Some(LastForest::Tree4);
                } else {
                    scan.action_6();
                    return Some(LastForest::Tree7);
                }
            } else {
                scan.action_6();
                return Some(LastForest::Tree0);
            }
        }
    } else {
        return last_node_301(scan);
    }
}

fn last_tree_3(scan: &mut Scan<'_>) -> Option<LastForest> {
    scan.column += 2;
    if scan.column >= scan.width as isize - 2 {
        return Some(if scan.column > scan.width as isize - 2 {
            LastForest::Break02
        } else {
            LastForest::Break13
        });
    }
    if scan.foreground(0, 0) {
        if scan.foreground(-1, 1) {
            if scan.foreground(-2, 0) {
                return last_node_306(scan);
            } else {
                scan.action_11();
                return Some(LastForest::Tree6);
            }
        } else {
            if scan.foreground(0, 1) {
                if scan.foreground(-1, 2) {
                    if scan.foreground(-2, 1) {
                        if scan.foreground(-2, 0) {
                            return last_node_311(scan);
                        } else {
                            scan.action_12();
                            return Some(LastForest::Tree4);
                        }
                    } else {
                        scan.action_12();
                        return Some(LastForest::Tree4);
                    }
                } else {
                    scan.action_6();
                    return Some(LastForest::Tree7);
                }
            } else {
                scan.action_6();
                return Some(LastForest::Tree0);
            }
        }
    } else {
        return last_node_301(scan);
    }
}

fn last_tree_4(scan: &mut Scan<'_>) -> Option<LastForest> {
    scan.column += 2;
    if scan.column >= scan.width as isize - 2 {
        return Some(if scan.column > scan.width as isize - 2 {
            LastForest::Break02
        } else {
            LastForest::Break14
        });
    }
    if scan.foreground(0, 0) {
        if scan.foreground(-1, 1) {
            scan.action_4();
            return Some(LastForest::Tree6);
        } else {
            if scan.foreground(0, 1) {
                if scan.foreground(-1, 2) {
                    if scan.foreground(-2, 1) {
                        scan.action_5();
                        return Some(LastForest::Tree4);
                    } else {
                        scan.action_12();
                        return Some(LastForest::Tree4);
                    }
                } else {
                    scan.action_6();
                    return Some(LastForest::Tree7);
                }
            } else {
                scan.action_6();
                return Some(LastForest::Tree0);
            }
        }
    } else {
        if scan.foreground(0, 1) {
            if scan.foreground(-1, 1) {
                scan.action_4();
                return Some(LastForest::Tree5);
            } else {
                if scan.foreground(-1, 2) {
                    return last_node_279(scan);
                } else {
                    scan.action_4();
                    return Some(LastForest::Tree3);
                }
            }
        } else {
            scan.action_1();
            return Some(LastForest::Tree1);
        }
    }
}

fn last_tree_5(scan: &mut Scan<'_>) -> Option<LastForest> {
    scan.column += 2;
    if scan.column >= scan.width as isize - 2 {
        return Some(if scan.column > scan.width as isize - 2 {
            LastForest::Break02
        } else {
            LastForest::Break15
        });
    }
    if scan.foreground(0, 0) {
        return last_node_319(scan);
    } else {
        return last_node_282(scan);
    }
}

fn last_tree_6(scan: &mut Scan<'_>) -> Option<LastForest> {
    scan.column += 2;
    if scan.column >= scan.width as isize - 2 {
        return Some(if scan.column > scan.width as isize - 2 {
            LastForest::Break03
        } else {
            LastForest::Break16
        });
    }
    if scan.foreground(0, 0) {
        if scan.foreground(0, -1) {
            return last_node_319(scan);
        } else {
            if scan.foreground(-1, 1) {
                if scan.foreground(-1, 0) {
                    scan.action_4();
                    return Some(LastForest::Tree6);
                } else {
                    return last_node_287(scan);
                }
            } else {
                if scan.foreground(0, 1) {
                    if scan.foreground(-1, 2) {
                        if scan.foreground(-1, 0) {
                            return last_node_279(scan);
                        } else {
                            return last_node_292(scan);
                        }
                    } else {
                        if scan.foreground(-1, 0) {
                            scan.action_4();
                            return Some(LastForest::Tree3);
                        } else {
                            scan.action_3();
                            return Some(LastForest::Tree2);
                        }
                    }
                } else {
                    if scan.foreground(-1, 0) {
                        scan.action_4();
                        return Some(LastForest::Tree0);
                    } else {
                        scan.action_3();
                        return Some(LastForest::Tree0);
                    }
                }
            }
        }
    } else {
        return last_node_282(scan);
    }
}

fn last_tree_7(scan: &mut Scan<'_>) -> Option<LastForest> {
    scan.column += 2;
    if scan.column >= scan.width as isize - 2 {
        return Some(if scan.column > scan.width as isize - 2 {
            LastForest::Break02
        } else {
            LastForest::Break17
        });
    }
    if scan.foreground(0, 0) {
        if scan.foreground(-1, 1) {
            if scan.foreground(-2, 0) {
                if scan.foreground(-1, -2) {
                    return last_node_306(scan);
                } else {
                    scan.action_11();
                    return Some(LastForest::Tree6);
                }
            } else {
                scan.action_11();
                return Some(LastForest::Tree6);
            }
        } else {
            if scan.foreground(0, 1) {
                if scan.foreground(-1, 2) {
                    if scan.foreground(-2, 1) {
                        if scan.foreground(-2, 0) {
                            if scan.foreground(-1, -2) {
                                return last_node_311(scan);
                            } else {
                                scan.action_12();
                                return Some(LastForest::Tree4);
                            }
                        } else {
                            scan.action_12();
                            return Some(LastForest::Tree4);
                        }
                    } else {
                        scan.action_12();
                        return Some(LastForest::Tree4);
                    }
                } else {
                    scan.action_6();
                    return Some(LastForest::Tree7);
                }
            } else {
                scan.action_6();
                return Some(LastForest::Tree0);
            }
        }
    } else {
        return last_node_301(scan);
    }
}

pub(super) fn run_lastline(scan: &mut Scan<'_>) {
    let mut state = LastForest::Tree0;
    loop {
        let next = match state {
            LastForest::Tree0 => last_tree_0(scan),
            LastForest::Tree1 => last_tree_1(scan),
            LastForest::Tree2 => last_tree_2(scan),
            LastForest::Tree3 => last_tree_3(scan),
            LastForest::Tree4 => last_tree_4(scan),
            LastForest::Tree5 => last_tree_5(scan),
            LastForest::Tree6 => last_tree_6(scan),
            LastForest::Tree7 => last_tree_7(scan),
            LastForest::Break00 => {
                if scan.foreground(0, 0) {
                    match last_node_343(scan) {
                        Some(next) => state = next,
                        None => return,
                    }
                    continue;
                } else {
                    scan.action_1();
                }
                return;
            }
            LastForest::Break01 => {
                if scan.foreground(0, 0) {
                    match last_node_344(scan) {
                        Some(next) => state = next,
                        None => return,
                    }
                    continue;
                } else {
                    scan.action_1();
                }
                return;
            }
            LastForest::Break02 => {
                if scan.foreground(0, 0) {
                    scan.action_6();
                } else {
                    scan.action_1();
                }
                return;
            }
            LastForest::Break03 => {
                if scan.foreground(0, 0) {
                    if scan.foreground(0, -1) {
                        scan.action_6();
                    } else {
                        match last_node_347(scan) {
                            Some(next) => state = next,
                            None => return,
                        }
                        continue;
                    }
                } else {
                    scan.action_1();
                }
                return;
            }
            LastForest::Break10 => {
                if scan.foreground(0, 0) {
                    match last_node_348(scan) {
                        Some(next) => state = next,
                        None => return,
                    }
                    continue;
                } else {
                    match last_node_349(scan) {
                        Some(next) => state = next,
                        None => return,
                    }
                    continue;
                }
            }
            LastForest::Break11 => {
                if scan.foreground(0, 0) {
                    if scan.foreground(-1, 1) {
                        if scan.foreground(-1, 0) {
                            scan.action_4();
                        } else {
                            if scan.foreground(-1, -1) {
                                match last_node_353(scan) {
                                    Some(next) => state = next,
                                    None => return,
                                }
                                continue;
                            } else {
                                scan.action_4();
                            }
                        }
                    } else {
                        match last_node_344(scan) {
                            Some(next) => state = next,
                            None => return,
                        }
                        continue;
                    }
                } else {
                    match last_node_349(scan) {
                        Some(next) => state = next,
                        None => return,
                    }
                    continue;
                }
                return;
            }
            LastForest::Break12 => {
                if scan.foreground(0, 0) {
                    if scan.foreground(-1, 1) {
                        scan.action_11();
                    } else {
                        scan.action_6();
                    }
                } else {
                    match last_node_355(scan) {
                        Some(next) => state = next,
                        None => return,
                    }
                    continue;
                }
                return;
            }
            LastForest::Break13 => {
                if scan.foreground(0, 0) {
                    if scan.foreground(-1, 1) {
                        if scan.foreground(-2, 0) {
                            match last_node_359(scan) {
                                Some(next) => state = next,
                                None => return,
                            }
                            continue;
                        } else {
                            scan.action_11();
                        }
                    } else {
                        scan.action_6();
                    }
                } else {
                    match last_node_355(scan) {
                        Some(next) => state = next,
                        None => return,
                    }
                    continue;
                }
                return;
            }
            LastForest::Break14 => {
                if scan.foreground(0, 0) {
                    if scan.foreground(-1, 1) {
                        scan.action_4();
                    } else {
                        scan.action_6();
                    }
                } else {
                    if scan.foreground(0, 1) {
                        scan.action_4();
                    } else {
                        scan.action_1();
                    }
                }
                return;
            }
            LastForest::Break15 => {
                if scan.foreground(0, 0) {
                    match last_node_362(scan) {
                        Some(next) => state = next,
                        None => return,
                    }
                    continue;
                } else {
                    match last_node_349(scan) {
                        Some(next) => state = next,
                        None => return,
                    }
                    continue;
                }
            }
            LastForest::Break16 => {
                if scan.foreground(0, 0) {
                    if scan.foreground(0, -1) {
                        match last_node_362(scan) {
                            Some(next) => state = next,
                            None => return,
                        }
                        continue;
                    } else {
                        if scan.foreground(-1, 1) {
                            if scan.foreground(-1, 0) {
                                scan.action_4();
                            } else {
                                match last_node_353(scan) {
                                    Some(next) => state = next,
                                    None => return,
                                }
                                continue;
                            }
                        } else {
                            match last_node_347(scan) {
                                Some(next) => state = next,
                                None => return,
                            }
                            continue;
                        }
                    }
                } else {
                    match last_node_349(scan) {
                        Some(next) => state = next,
                        None => return,
                    }
                    continue;
                }
                return;
            }
            LastForest::Break17 => {
                if scan.foreground(0, 0) {
                    if scan.foreground(-1, 1) {
                        if scan.foreground(-2, 0) {
                            if scan.foreground(-1, -2) {
                                match last_node_359(scan) {
                                    Some(next) => state = next,
                                    None => return,
                                }
                                continue;
                            } else {
                                scan.action_11();
                            }
                        } else {
                            scan.action_11();
                        }
                    } else {
                        scan.action_6();
                    }
                } else {
                    match last_node_355(scan) {
                        Some(next) => state = next,
                        None => return,
                    }
                    continue;
                }
                return;
            }
        };
        state = match next {
            Some(next) => next,
            None => return,
        };
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SingleForest {
    Tree0,
    Tree1,
    Break00,
    Break01,
    Break10,
    Break11,
}

#[inline(always)]
fn single_node_372(scan: &mut Scan<'_>) -> Option<SingleForest> {
    if scan.foreground(0, 1) {
        scan.action_2();
        return Some(SingleForest::Tree1);
    } else {
        scan.action_1();
        return Some(SingleForest::Tree0);
    }
}

#[inline(always)]
fn single_node_375(scan: &mut Scan<'_>) -> Option<SingleForest> {
    if scan.foreground(0, 1) {
        scan.action_2();
    } else {
        scan.action_1();
    }
    return None;
}

fn single_tree_0(scan: &mut Scan<'_>) -> Option<SingleForest> {
    scan.column += 2;
    if scan.column >= scan.width as isize - 2 {
        return Some(if scan.column > scan.width as isize - 2 {
            SingleForest::Break00
        } else {
            SingleForest::Break10
        });
    }
    if scan.foreground(0, 0) {
        if scan.foreground(0, 1) {
            scan.action_2();
            return Some(SingleForest::Tree1);
        } else {
            scan.action_2();
            return Some(SingleForest::Tree0);
        }
    } else {
        return single_node_372(scan);
    }
}

fn single_tree_1(scan: &mut Scan<'_>) -> Option<SingleForest> {
    scan.column += 2;
    if scan.column >= scan.width as isize - 2 {
        return Some(if scan.column > scan.width as isize - 2 {
            SingleForest::Break01
        } else {
            SingleForest::Break11
        });
    }
    if scan.foreground(0, 0) {
        if scan.foreground(0, 1) {
            scan.action_6();
            return Some(SingleForest::Tree1);
        } else {
            scan.action_6();
            return Some(SingleForest::Tree0);
        }
    } else {
        return single_node_372(scan);
    }
}

pub(super) fn run_singleline(scan: &mut Scan<'_>) {
    let mut state = SingleForest::Tree0;
    loop {
        let next = match state {
            SingleForest::Tree0 => single_tree_0(scan),
            SingleForest::Tree1 => single_tree_1(scan),
            SingleForest::Break00 => {
                if scan.foreground(0, 0) {
                    scan.action_2();
                } else {
                    scan.action_1();
                }
                return;
            }
            SingleForest::Break01 => {
                if scan.foreground(0, 0) {
                    scan.action_6();
                } else {
                    scan.action_1();
                }
                return;
            }
            SingleForest::Break10 => {
                if scan.foreground(0, 0) {
                    if scan.foreground(0, 1) {
                        scan.action_2();
                    } else {
                        scan.action_2();
                    }
                } else {
                    match single_node_375(scan) {
                        Some(next) => state = next,
                        None => return,
                    }
                    continue;
                }
                return;
            }
            SingleForest::Break11 => {
                if scan.foreground(0, 0) {
                    if scan.foreground(0, 1) {
                        scan.action_6();
                    } else {
                        scan.action_6();
                    }
                } else {
                    match single_node_375(scan) {
                        Some(next) => state = next,
                        None => return,
                    }
                    continue;
                }
                return;
            }
        };
        state = match next {
            Some(next) => next,
            None => return,
        };
    }
}
