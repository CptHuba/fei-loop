# Glossary

**Status:** Accepted
**Last updated:** 2026-12-20

Shared vocabulary for fei-loop. Use these terms consistently in docs, code and discussion.

## Control and vehicles

| Term | Meaning |
|---|---|
| **Plant** | The system being controlled: here, the simulated vehicle. |
| **Setpoint** | The desired value the controller tries to reach (e.g. 10° pitch). |
| **Error** | Setpoint minus measurement. |
| **Controller** | Turns setpoint and measurement into actuator commands (e.g. PID). |
| **PID** | Proportional–Integral–Derivative controller. Kp, Ki, Kd are its gains. |
| **Actuator** | What physically acts on the vehicle: motors on a quadcopter, control surfaces on a plane. |
| **Sensor** | Measures the vehicle's motion (e.g. an IMU). Measures; never acts. |
| **IMU** | Inertial Measurement Unit: gyroscope (angular rate) + accelerometer (specific force). |
| **True state** | What the vehicle is actually doing in the simulation. |
| **Measured state** | What sensors report: true state plus noise, bias, delay. |
| **Estimated state** | What filters or estimators infer from measurements. |
| **Disturbance** | An unwanted external input (e.g. a gust) the controller must reject. |
| **Filter** | Processes one signal, e.g. a low-pass filter removing high-frequency noise. |
| **Estimator** | Combines several measurements into a state estimate (complementary, Kalman). |
| **DOF** | Degrees of freedom. 6-DOF = 3 rotational (roll, pitch, yaw) + 3 translational (x, y, z). |
| **Quaternion** | A four-component representation of 3D orientation, free of gimbal lock. |
| **Rigid body** | An idealized object whose shape does not deform; moves under forces and moments. |

## Graph and simulation

| Term | Meaning |
|---|---|
| **Graph** | A set of nodes and the connections between them. |
| **Node** | One processing block (Source, PID, Plant…), an instance of a node type. |
| **Port** | A named input or output of a node. Each input takes exactly one, one or more, or zero or more connections; no value is ever invented for a missing wire. |
| **Connection / wire** | Links one output port to one input port. |
| **Signal** | The value flowing along a connection over time. Signals are typed. |
| **Signal type** | The kind of value on a port: `Scalar` in M1; `Vec3`, `Quaternion` later. |
| **Parameter** | A user-set node value (e.g. Kp). Changes only when edited, not every step. |
| **Direct feedthrough** | A node input whose current value affects the node's output in the same step (PID, Sum). Independent of whether the node has state. |
| **Algebraic loop** | A cycle in which every node has direct feedthrough: an equation, not a computable order. Invalid in fei-loop. |
| **Delay** | A node that outputs its input from earlier steps; no direct feedthrough, so it breaks loops. |
| **Validation** | Checking that a graph can run: required inputs connected, types compatible, execution order defined. |
| **Parameter edit** | Changing a parameter value. Applies live. |
| **Structural edit** | Adding/removing nodes or changing connections. Pauses or resets the run. |
| **Step / timestep** | One fixed-size advance of simulation time. |
| **Simulation time** | Time inside the simulation. Independent of the wall clock. |
| **Driver** | Decides *when* the engine steps: the live driver paces to real time; tests step as fast as possible. |
| **Headless** | Running without any UI. |
| **Deterministic** | Same inputs and seeds → identical outputs. |
