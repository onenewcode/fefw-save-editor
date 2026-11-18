"""Run all structured UI verifier regression groups."""

import unittest

from verify_ui_cases.test_configuration_catalog import ConfigurationCatalogTests
from verify_ui_cases.test_configuration_filesystem_ocr import (
    ConfigurationFilesystemAndOcrTests,
)
from verify_ui_cases.test_configuration_runtime import ConfigurationRuntimeTests
from verify_ui_cases.test_fixture import (
    FixtureExclusionTests,
    FixtureSafetyTests,
)
from verify_ui_cases.test_orchestration_filesystem import (
    OrchestrationFilesystemTests,
)
from verify_ui_cases.test_orchestration_lifecycle import (
    OrchestrationLifecycleTests,
)
from verify_ui_cases.test_orchestration_sessions import OrchestrationSessionTests
from verify_ui_cases.test_orchestration_visual import OrchestrationVisualTests
from verify_ui_cases.test_platform_drivers import (
    MacOSCaptureNormalizationTests,
    MacOSWindowTests,
    PlatformSelectionTests,
    WindowsInputMappingTests,
    WindowsWindowTests,
)
from verify_ui_cases.test_process import (
    NativeDriverTests,
    NativeProcessExitTests,
    NativeWindowFailureTests,
)
from verify_ui_cases.test_structure import PythonStructureTests


if __name__ == "__main__":
    unittest.main()
