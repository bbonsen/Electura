<?xml version="1.0" encoding="utf-8"?>
<!DOCTYPE eagle SYSTEM "eagle.dtd">
<!-- Written by hand for the tests of Electura. -->
<eagle version="9.6.2">
<drawing>
<settings/>
<grid distance="0.1" unitdist="inch" unit="inch" style="lines" multiple="1" display="no" altdistance="0.01" altunitdist="inch" altunit="inch"/>
<layers>
<layer number="1" name="Top" color="4" fill="1" visible="yes" active="yes"/>
<layer number="16" name="Bottom" color="1" fill="1" visible="yes" active="yes"/>
<layer number="17" name="Pads" color="2" fill="1" visible="yes" active="yes"/>
<layer number="18" name="Vias" color="2" fill="1" visible="yes" active="yes"/>
<layer number="19" name="Unrouted" color="6" fill="1" visible="yes" active="yes"/>
<layer number="20" name="Dimension" color="15" fill="1" visible="yes" active="yes"/>
<layer number="21" name="tPlace" color="7" fill="1" visible="yes" active="yes"/>
<layer number="22" name="bPlace" color="7" fill="1" visible="yes" active="yes"/>
<layer number="91" name="Nets" color="2" fill="1" visible="yes" active="yes"/>
<layer number="94" name="Symbols" color="4" fill="1" visible="yes" active="yes"/>
</layers>
<schematic>
<libraries>
<library name="test">
<packages>
<package name="R0805">
<description>&lt;b&gt;RESISTOR&lt;/b&gt;&lt;p&gt; two pads</description>
<smd name="1" x="-1" y="0" dx="1.2" dy="1.4" layer="1"/>
<smd name="2" x="1" y="0" dx="1.2" dy="1.4" layer="1"/>
<wire x1="-0.3" y1="0.7" x2="0.3" y2="0.7" width="0.15" layer="21"/>
<wire x1="-0.3" y1="-0.7" x2="0.3" y2="-0.7" width="0.15" layer="21"/>
<text x="-1.5" y="1" size="1" layer="25">&gt;NAME</text>
<text x="-1.5" y="-2" size="1" layer="27">&gt;VALUE</text>
</package>
<package name="SO8">
<smd name="1" x="-1.905" y="-2.6" dx="0.6" dy="2.2" layer="1"/>
<smd name="2" x="-0.635" y="-2.6" dx="0.6" dy="2.2" layer="1"/>
<smd name="3" x="0.635" y="-2.6" dx="0.6" dy="2.2" layer="1"/>
<smd name="4" x="1.905" y="-2.6" dx="0.6" dy="2.2" layer="1"/>
<smd name="5" x="1.905" y="2.6" dx="0.6" dy="2.2" layer="1" roundness="50"/>
<smd name="6" x="0.635" y="2.6" dx="0.6" dy="2.2" layer="1"/>
<smd name="7" x="-0.635" y="2.6" dx="0.6" dy="2.2" layer="1"/>
<smd name="8" x="-1.905" y="2.6" dx="0.6" dy="2.2" layer="1"/>
<circle x="-1.9" y="-0.7" radius="0.3" width="0" layer="21"/>
</package>
<package name="PIN2">
<pad name="1" x="0" y="0" drill="1" diameter="1.8" shape="square"/>
<pad name="2" x="2.54" y="0" drill="1" shape="long" rot="R90"/>
<pad name="M1" x="5.08" y="0" drill="1.2" diameter="2.4" shape="octagon"/>
<pad name="M2" x="7.62" y="0" drill="1.2" diameter="2.4" shape="octagon"/>
<wire x1="-1.27" y1="-1.27" x2="8.89" y2="-1.27" width="0.2" layer="51"/>
<rectangle x1="-1" y1="-3" x2="1" y2="-2" layer="41"/>
</package>
</packages>
<symbols>
<symbol name="R">
<wire x1="-2.54" y1="-0.889" x2="2.54" y2="-0.889" width="0.254" layer="94"/>
<wire x1="2.54" y1="-0.889" x2="2.54" y2="0.889" width="0.254" layer="94"/>
<wire x1="2.54" y1="0.889" x2="-2.54" y2="0.889" width="0.254" layer="94"/>
<wire x1="-2.54" y1="0.889" x2="-2.54" y2="-0.889" width="0.254" layer="94"/>
<text x="-3.81" y="1.4986" size="1.778" layer="95">&gt;NAME</text>
<pin name="1" x="-5.08" y="0" visible="off" length="short" direction="pas" swaplevel="1"/>
<pin name="2" x="5.08" y="0" visible="off" length="short" direction="pas" swaplevel="1" rot="R180"/>
</symbol>
<symbol name="OPAMP">
<wire x1="-5.08" y1="5.08" x2="-5.08" y2="-5.08" width="0.4064" layer="94"/>
<wire x1="-5.08" y1="-5.08" x2="5.08" y2="0" width="0.4064" layer="94"/>
<wire x1="5.08" y1="0" x2="-5.08" y2="5.08" width="0.4064" layer="94"/>
<pin name="IN+" x="-7.62" y="2.54" visible="pad" length="short" direction="in"/>
<pin name="IN-" x="-7.62" y="-2.54" visible="pad" length="short" direction="in"/>
<pin name="OUT" x="7.62" y="0" visible="pad" length="short" direction="out" rot="R180"/>
</symbol>
<symbol name="PWRN">
<pin name="GND" x="0" y="-7.62" visible="pad" length="middle" direction="pwr" rot="R90"/>
<pin name="VCC" x="0" y="7.62" visible="pad" length="middle" direction="pwr" rot="R270"/>
</symbol>
<symbol name="CON">
<pin name="A" x="0" y="0" direction="pas" rot="R180"/>
<pin name="B" x="0" y="-2.54" direction="pas" rot="R180"/>
<pin name="SHIELD" x="0" y="-5.08" direction="pas" rot="R180"/>
</symbol>
<symbol name="GND">
<wire x1="-1.905" y1="0" x2="1.905" y2="0" width="0.254" layer="94"/>
<text x="-2.54" y="-2.54" size="1.778" layer="96">&gt;VALUE</text>
<pin name="GND" x="0" y="2.54" visible="off" length="short" direction="sup" rot="R270"/>
</symbol>
<symbol name="VCC">
<circle x="0" y="1.27" radius="1.27" width="0.254" layer="94"/>
<pin name="VCC" x="0" y="-2.54" visible="off" length="short" direction="sup" rot="R90"/>
</symbol>
<symbol name="FRAME"><frame x1="0" y1="0" x2="180" y2="130" columns="6" rows="4" layer="94"/><text x="100" y="5" size="2" layer="94">&gt;DRAWING_NAME</text></symbol>
</symbols>
<devicesets>
<deviceset name="R" prefix="R" uservalue="yes"><description>Resistor</description><gates><gate name="G$1" symbol="R" x="0" y="0"/></gates>
<devices><device name="0805" package="R0805"><connects><connect gate="G$1" pin="1" pad="1"/><connect gate="G$1" pin="2" pad="2"/></connects>
<technologies><technology name=""><attribute name="MF" value="Acme" constant="no"/></technology></technologies></device></devices></deviceset>
<deviceset name="DUAL*" prefix="IC"><gates><gate name="A" symbol="OPAMP" x="0" y="0" swaplevel="1"/><gate name="B" symbol="OPAMP" x="0" y="-20" swaplevel="1"/><gate name="P" symbol="PWRN" x="0" y="0" addlevel="request"/></gates>
<devices><device name="D" package="SO8"><connects><connect gate="A" pin="IN+" pad="3"/><connect gate="A" pin="IN-" pad="2"/><connect gate="A" pin="OUT" pad="1"/>
<connect gate="B" pin="IN+" pad="5"/><connect gate="B" pin="IN-" pad="6"/><connect gate="B" pin="OUT" pad="7"/><connect gate="P" pin="GND" pad="4"/><connect gate="P" pin="VCC" pad="8"/></connects>
<technologies><technology name="072"/></technologies></device></devices></deviceset>
<deviceset name="CON2" prefix="X"><gates><gate name="G$1" symbol="CON" x="0" y="0"/></gates>
<devices><device name="" package="PIN2"><connects><connect gate="G$1" pin="A" pad="1"/><connect gate="G$1" pin="B" pad="2"/><connect gate="G$1" pin="SHIELD" pad="M1 M2"/></connects>
<technologies><technology name=""/></technologies></device></devices></deviceset>
<deviceset name="GND" prefix="GND"><gates><gate name="1" symbol="GND" x="0" y="0"/></gates><devices><device name=""><technologies><technology name=""/></technologies></device></devices></deviceset>
<deviceset name="VCC" prefix="P+"><gates><gate name="1" symbol="VCC" x="0" y="0"/></gates><devices><device name=""><technologies><technology name=""/></technologies></device></devices></deviceset>
<deviceset name="FRAME" prefix="FRAME"><gates><gate name="G$1" symbol="FRAME" x="0" y="0"/></gates><devices><device name=""><technologies><technology name=""/></technologies></device></devices></deviceset>
</devicesets>
</library>
</libraries>
<attributes/><variantdefs/>
<classes>
<class number="0" name="default" width="0.2" drill="0.3"><clearance class="0" value="0.15"/></class>
<class number="1" name="power" width="0.6" drill="0.4"><clearance class="1" value="0.25"/></class>
</classes>
<parts>
<part name="R1" library="test" deviceset="R" device="0805" value="1k"/>
<part name="R2" library="test" deviceset="R" device="0805" value="2k"/>
<part name="GND1" library="test" deviceset="GND" device=""/>
<part name="IC1" library="test" deviceset="DUAL*" device="D" technology="072"/>
</parts>
<sheets>
<sheet><description>Input</description><plain/><instances>
<instance part="R1" gate="G$1" x="0" y="0"/>
<instance part="IC1" gate="A" x="0" y="-30"/>
</instances><busses/><nets>
<net name="A" class="0">
<segment>
<wire x1="5.08" y1="0" x2="10.16" y2="0" width="0.1524" layer="91"/>
<label x="10.16" y="0" size="1.778" layer="95"/>
<pinref part="R1" gate="G$1" pin="2"/>
</segment>
</net>
<net name="N$1" class="0">
<segment>
<wire x1="-5.08" y1="0" x2="-10.16" y2="0" width="0.1524" layer="91"/>
<pinref part="R1" gate="G$1" pin="1"/>
</segment>
</net>
</nets></sheet>
<sheet><plain/><instances>
<instance part="R2" gate="G$1" x="10" y="10"/>
<instance part="GND1" gate="1" x="15.08" y="7.46"/>
<instance part="IC1" gate="B" x="60" y="30"/>
<instance part="IC1" gate="P" x="60" y="60"/>
</instances><busses/><nets>
<net name="A" class="0">
<segment>
<wire x1="4.92" y1="10" x2="0" y2="10" width="0.1524" layer="91"/>
<pinref part="R2" gate="G$1" pin="1"/>
</segment>
</net>
<net name="GND" class="0">
<segment>
<pinref part="R2" gate="G$1" pin="2"/>
<pinref part="GND1" gate="1" pin="GND"/>
</segment>
</net>
<net name="N$1" class="0">
<segment>
<wire x1="52.38" y1="32.54" x2="40" y2="32.54" width="0.1524" layer="91"/>
<pinref part="IC1" gate="B" pin="IN+"/>
</segment>
</net>
</nets></sheet>
</sheets>
</schematic>
</drawing>
</eagle>
