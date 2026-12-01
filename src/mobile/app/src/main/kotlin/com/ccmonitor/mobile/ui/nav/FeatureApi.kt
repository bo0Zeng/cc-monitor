package com.ccmonitor.mobile.ui.nav

/**
 * 公开面的记号：一个功能（`ui/<f>/`）给别的功能用的顶层声明标它；别的功能只许引标了它的（判据 `FeatureEdgesTest`）。
 * 只是记号，编进去什么都不做。功能与公共件之间不用它：公共件不点名功能，功能引公共件随便引。
 */
@Retention(AnnotationRetention.SOURCE)
@Target(AnnotationTarget.CLASS, AnnotationTarget.FUNCTION, AnnotationTarget.PROPERTY, AnnotationTarget.TYPEALIAS)
annotation class FeatureApi
