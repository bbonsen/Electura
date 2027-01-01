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
<schematic xreflabel="%F%N/%S.%C%R" xrefpart="/%S.%C%R">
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
<attributes/>
<variantdefs><variantdef name="SMALL"/></variantdefs>
<classes>
<class number="0" name="default" width="0.2" drill="0.3"><clearance class="0" value="0.15"/></class>
<class number="1" name="power" width="0.6" drill="0.4"><clearance class="1" value="0.25"/></class>
</classes>
<modules>
<module name="HALF" prefix="" dx="20.32" dy="20.32">
<ports><port name="IN" side="left" coord="0" direction="in"/><port name="OUT" side="right" coord="5.08" direction="out"/></ports>
<variantdefs/>
<parts>
<part name="R1" library="test" deviceset="R" device="0805" value="1k"/>
<part name="R2" library="test" deviceset="R" device="0805" value="2k"/>
<part name="GND1" library="test" deviceset="GND" device=""/>
</parts>
<sheets><sheet><plain/><instances>
<instance part="R1" gate="G$1" x="0" y="0"/>
<instance part="R2" gate="G$1" x="10.16" y="-7.62" rot="R90"/>
<instance part="GND1" gate="1" x="10.16" y="-17.78"/>
</instances><busses/><nets>
<net name="IN" class="0">
<segment>
<wire x1="-5.08" y1="0" x2="-10.16" y2="0" width="0.1524" layer="91"/>
<label x="-10.16" y="0" size="1.778" layer="95"/>
<pinref part="R1" gate="G$1" pin="1"/>
</segment>
</net>
<net name="OUT" class="0">
<segment>
<wire x1="5.08" y1="0" x2="10.16" y2="0" width="0.1524" layer="91"/>
<wire x1="10.16" y1="0" x2="10.16" y2="-2.54" width="0.1524" layer="91"/>
<pinref part="R1" gate="G$1" pin="2"/>
<pinref part="R2" gate="G$1" pin="2"/>
</segment>
</net>
<net name="GND" class="0">
<segment>
<wire x1="10.16" y1="-12.7" x2="10.16" y2="-15.24" width="0.1524" layer="91"/>
<pinref part="R2" gate="G$1" pin="1"/>
<pinref part="GND1" gate="1" pin="GND"/>
</segment>
</net>
</nets></sheet></sheets>
</module>
</modules>
<parts>
<part name="FRAME1" library="test" deviceset="FRAME" device=""/>
<part name="IC1" library="test" deviceset="DUAL*" device="D" technology="072"/>
<part name="R1" library="test" deviceset="R" device="0805" value="10k"><attribute name="MPN" value="ABC-1"/><variant name="SMALL" populate="no"/></part>
<part name="R2" library="test" deviceset="R" device="0805" value="4k7"/>
<part name="X1" library="test" deviceset="CON2" device=""/>
<part name="GND1" library="test" deviceset="GND" device=""/>
<part name="P+1" library="test" deviceset="VCC" device=""/>
</parts>
<sheets><sheet>
<plain>
<text x="20" y="100" size="2.54" layer="97">Two dividers
and a buffer</text>
<wire x1="0" y1="90" x2="50" y2="90" width="0.2" layer="97"/>
</plain>
<moduleinsts>
<moduleinst name="H1" module="HALF" x="121.92" y="58.42"/>
<moduleinst name="H2" module="HALF" offset="100" x="121.92" y="20.32" rot="MR0"/>
</moduleinsts>
<instances>
<instance part="FRAME1" gate="G$1" x="0" y="0"/>
<instance part="X1" gate="G$1" x="20.32" y="60.96"/>
<instance part="R1" gate="G$1" x="40.64" y="60.96"/>
<instance part="R2" gate="G$1" x="50.8" y="50.8" rot="R90"/>
<instance part="GND1" gate="1" x="50.8" y="40.64"/>
<instance part="P+1" gate="1" x="20.32" y="81.28"/>
<instance part="IC1" gate="A" x="76.2" y="58.42"/>
<instance part="IC1" gate="B" x="76.2" y="20.32" rot="MR0"/>
</instances>
<busses><bus name="CTRL:D[0..1],SIG"><segment><wire x1="0" y1="120" x2="30" y2="120" width="0.762" layer="92"/><label x="2" y="121" size="1.778" layer="95"/></segment></bus></busses>
<nets>
<net name="VCC" class="1">
<segment>
<wire x1="20.32" y1="78.74" x2="20.32" y2="60.96" width="0.1524" layer="91"/>
<pinref part="P+1" gate="1" pin="VCC"/>
<pinref part="X1" gate="G$1" pin="A"/>
</segment>
</net>
<net name="SIG" class="0">
<segment>
<wire x1="35.56" y1="60.96" x2="30.48" y2="60.96" width="0.1524" layer="91"/>
<wire x1="30.48" y1="60.96" x2="30.48" y2="66.04" width="0.1524" layer="91"/>
<label x="30.48" y="66.04" size="1.778" layer="95" rot="R90"/>
<pinref part="R1" gate="G$1" pin="1"/>
</segment>
<segment>
<wire x1="20.32" y1="58.42" x2="25.4" y2="58.42" width="0.1524" layer="91"/>
<label x="22" y="59" size="1.778" layer="95"/>
<pinref part="X1" gate="G$1" pin="B"/>
</segment>
</net>
<net name="N$1" class="0">
<segment>
<wire x1="45.72" y1="60.96" x2="50.8" y2="60.96" width="0.1524" layer="91"/>
<wire x1="50.8" y1="60.96" x2="50.8" y2="55.88" width="0.1524" layer="91"/>
<wire x1="50.8" y1="60.96" x2="68.58" y2="60.96" width="0.1524" layer="91"/>
<pinref part="R1" gate="G$1" pin="2"/>
<pinref part="R2" gate="G$1" pin="2"/>
<pinref part="IC1" gate="A" pin="IN+"/>
</segment>
</net>
<net name="GND" class="0">
<segment>
<wire x1="50.8" y1="45.72" x2="50.8" y2="43.18" width="0.1524" layer="91"/>
<pinref part="R2" gate="G$1" pin="1"/>
<pinref part="GND1" gate="1" pin="GND"/>
</segment>
<segment>
<wire x1="20.32" y1="55.88" x2="15.24" y2="55.88" width="0.1524" layer="91"/>
<label x="15.24" y="55.88" size="1.778" layer="95" rot="R180"/>
<pinref part="X1" gate="G$1" pin="SHIELD"/>
</segment>
</net>
<net name="N$2" class="0">
<segment>
<wire x1="68.58" y1="55.88" x2="66.04" y2="55.88" width="0.1524" layer="91"/>
<wire x1="66.04" y1="55.88" x2="66.04" y2="48.26" width="0.1524" layer="91"/>
<wire x1="66.04" y1="48.26" x2="88.9" y2="48.26" width="0.1524" layer="91"/>
<wire x1="88.9" y1="48.26" x2="88.9" y2="58.42" width="0.1524" layer="91"/>
<wire x1="88.9" y1="58.42" x2="83.82" y2="58.42" width="0.1524" layer="91"/>
<wire x1="88.9" y1="58.42" x2="106.68" y2="58.42" width="0.1524" layer="91"/>
<pinref part="IC1" gate="A" pin="IN-"/>
<pinref part="IC1" gate="A" pin="OUT"/>
<portref moduleinst="H1" port="IN"/>
</segment>
</net>
<net name="DIV" class="0">
<segment>
<wire x1="137.16" y1="63.5" x2="144.78" y2="63.5" width="0.1524" layer="91"/>
<wire x1="144.78" y1="63.5" x2="144.78" y2="20.32" width="0.1524" layer="91"/>
<wire x1="144.78" y1="20.32" x2="137.16" y2="20.32" width="0.1524" layer="91"/>
<portref moduleinst="H1" port="OUT"/>
<portref moduleinst="H2" port="IN"/>
</segment>
<segment>
<wire x1="83.82" y1="22.86" x2="97.79" y2="22.86" width="0.1524" layer="91"/>
<wire x1="97.79" y1="22.86" x2="97.79" y2="58.42" width="0.1524" layer="91"/>
<pinref part="IC1" gate="B" pin="IN+"/>
</segment>
</net>
<net name="FB" class="0">
<segment>
<wire x1="68.58" y1="20.32" x2="63.5" y2="20.32" width="0.1524" layer="91"/>
<wire x1="63.5" y1="20.32" x2="63.5" y2="10.16" width="0.1524" layer="91"/>
<wire x1="63.5" y1="10.16" x2="83.82" y2="10.16" width="0.1524" layer="91"/>
<wire x1="83.82" y1="10.16" x2="83.82" y2="17.78" width="0.1524" layer="91"/>
<pinref part="IC1" gate="B" pin="OUT"/>
<pinref part="IC1" gate="B" pin="IN-"/>
</segment>
</net>
</nets>
</sheet></sheets>
</schematic>
</drawing>
</eagle>
