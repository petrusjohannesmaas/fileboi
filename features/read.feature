Feature: Read a markdown file
  Someone reads a markdown file with its tables lined up.

  Background:
    Given a folder with "docs/, .env, notes.md, table.md"

  Scenario: A long table cell is cut, and t shows all of it
    When I press "G"
    And I press "Enter"
    Then the screen shows "┌"
    And the screen shows "…"
    And the screen shows "Press t to see them"
    And the screen does not show "up to the very last"
    When I press "t"
    Then the screen shows "up to the very last"
    And the screen does not show "…"

  Scenario: Closing the reader goes back to the folder
    When I press "j"
    And I press "Enter"
    Then the screen does not show "table.md"
    When I press "q"
    Then the screen shows "table.md"
